//! The Orc Notes sync service, `orcnotes-sync`: the owner hosts it to sync
//! their own machines. It numbers, stores, and passes on each machine's
//! operations and never runs the rules
//! ([ADR 0017](../../../docs/adr/0017-sync-service-stores-and-relays.md)).
//!
//! Phase 1 of the `sync-service` track built machines and their tokens, the
//! machine API's connect, hello, and live stream, the web UI, health,
//! limits, and backups; phase 3 adds operations: machines send them, and the
//! service numbers, stores, and relays them.

// Handlers refuse by returning the finished `Response` as the error, which is
// what axum sends; boxing it would only add an allocation per refusal.
#![allow(clippy::result_large_err)]

pub mod api;
pub mod backup;
pub mod clock;
pub mod config;
pub mod limits;
pub mod live;
pub mod ops;
pub mod secrets;
pub mod store;
pub mod web;

use crate::clock::Clock;
use crate::config::Config;
use crate::limits::Limiter;
use crate::live::Live;
use crate::store::Store;
use axum::Router;
use axum::extract::{DefaultBodyLimit, MatchedPath, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::watch;

/// The service's version: the workspace's, which Orc Notes shares.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The largest request body the service reads.
pub const BODY_LIMIT: usize = 64 * 1024;
/// How long a request other than the live stream may take.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a stopping service waits for open connections to finish.
pub const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);
/// How long a connection may take to send a request's headers, so a client
/// that sends them slowly, or not at all, can't hold a connection open.
pub const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(30);
/// How many connections the service serves at once: at most 64 are live
/// streams, so this leaves room for the web UI and machines' requests while
/// bounding what a flood of connections can take.
pub const MAX_CONNECTIONS: usize = 512;
/// How often the live stream sends a keep-alive.
pub const KEEP_ALIVE: Duration = Duration::from_secs(15);

/// The content security policy on every response: no scripts, no frames,
/// styles and images only from the service itself.
pub const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; style-src 'self'; img-src 'self'; form-action 'self'; frame-ancestors 'none'";

/// Where the service writes its log lines.
pub type LogSink = Arc<dyn Fn(&str) + Send + Sync>;

/// What a running service shares with every request.
pub struct AppState {
    pub store: Store,
    pub clock: Arc<dyn Clock>,
    pub live: Arc<Live>,
    /// The SHA-256 of the admin secret; the secret itself isn't kept.
    pub secret_digest: [u8; 32],
    /// Marks the sessions made since this start: random at each start, so
    /// restarting, as a changed secret needs, signs every browser out.
    pub secret_fingerprint: String,
    pub public_url: String,
    pub trust_proxy: bool,
    pub connects: Limiter,
    pub sign_ins: Limiter,
    pub machine_requests: Limiter,
    pub log: LogSink,
    pub shutdown: watch::Receiver<bool>,
    pub keep_alive: Duration,
    /// How many seconds each machine's clock was ahead of the service's at
    /// its last request, by machine; kept in memory only, never stored.
    pub skews: std::sync::Mutex<std::collections::HashMap<i64, i64>>,
    /// Runs between a stream's sign-in and its registration, so a test can
    /// make a removal or a reconnect land there.
    #[doc(hidden)]
    pub before_stream_registers: Option<StreamHook>,
}

/// A test hook on a stream that is about to register.
pub type StreamHook = Arc<dyn Fn(&AppState, &store::Machine) + Send + Sync>;

impl AppState {
    pub fn log(&self, line: &str) {
        (self.log)(&format!("{} {line}", clock::format(self.clock.now())));
    }
}

/// What tests and `main` may set beyond the environment's settings.
pub struct Options {
    pub clock: Arc<dyn Clock>,
    pub log: LogSink,
    pub keep_alive: Duration,
    /// How long a connection may take to send a request's headers, and stay
    /// idle between requests.
    pub header_read_timeout: Duration,
    /// How many connections the service serves at once; more wait.
    pub max_connections: usize,
    #[doc(hidden)]
    pub before_stream_registers: Option<StreamHook>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            clock: Arc::new(clock::SystemClock),
            log: Arc::new(|line: &str| println!("{line}")),
            keep_alive: KEEP_ALIVE,
            header_read_timeout: HEADER_READ_TIMEOUT,
            max_connections: MAX_CONNECTIONS,
            before_stream_registers: None,
        }
    }
}

/// A started service.
pub struct Running {
    pub addr: SocketAddr,
    pub state: Arc<AppState>,
    shutdown: watch::Sender<bool>,
    task: tokio::task::JoinHandle<std::io::Result<()>>,
}

impl Running {
    /// Stops the service, closing its live streams, and waits for it.
    pub async fn stop(self) -> std::io::Result<()> {
        let _ = self.shutdown.send(true);
        self.task.await.map_err(std::io::Error::other)?
    }

    /// Waits until the service stops on its own.
    pub async fn wait(self) -> std::io::Result<()> {
        self.task.await.map_err(std::io::Error::other)?
    }

    /// A sender that stops the service.
    pub fn stopper(&self) -> watch::Sender<bool> {
        self.shutdown.clone()
    }
}

/// Why the service couldn't start.
#[derive(Debug)]
pub struct StartError(pub String);

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StartError {}

/// Checks the data folder, opens the database, binds the port, and starts
/// serving, with the nightly backup running beside it.
pub async fn start(config: Config, options: Options) -> Result<Running, StartError> {
    check_data_dir(&config.data_dir)?;
    let now = options.clock.now();
    let store = Store::open(&config.data_dir, now).map_err(|error| StartError(error.0))?;
    let secret_digest = secrets::digest(config.admin_secret.expose());
    // Random at each start, so nothing stored is derived from the secret: a
    // copy of the database or a backup gives no way to test guesses at it.
    // Restarting, as a changed secret needs, signs every browser out.
    let secret_fingerprint = secrets::random_hex();
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let state = Arc::new(AppState {
        store,
        clock: options.clock,
        live: Arc::new(Live::default()),
        secret_digest,
        secret_fingerprint,
        public_url: config.public_url.clone(),
        trust_proxy: config.trust_proxy,
        connects: Limiter::new(limits::CONNECTS),
        sign_ins: Limiter::new(limits::SIGN_INS),
        machine_requests: Limiter::new(limits::MACHINE_REQUESTS),
        log: options.log,
        shutdown: shutdown_rx.clone(),
        keep_alive: options.keep_alive,
        skews: Default::default(),
        before_stream_registers: options.before_stream_registers,
    });

    let listener = tokio::net::TcpListener::bind((config.bind, config.port))
        .await
        .map_err(|error| {
            StartError(format!(
                "orcnotes-sync couldn't listen on {}:{}: {error}. Set {} to a free port.",
                config.bind,
                config.port,
                config::PORT
            ))
        })?;
    let addr = listener
        .local_addr()
        .map_err(|error| StartError(format!("orcnotes-sync couldn't read its address: {error}")))?;
    state.log(&format!(
        "orcnotes-sync {VERSION} listening on {addr}, data in {}, public at {}",
        config.data_dir.display(),
        config.public_url
    ));

    if state.store.rewrite_owed().unwrap_or(true) {
        state.log(
            "couldn't write the database afresh after an earlier drop, so dropped text may still be readable in its files until a machine asks for a drop again or the service restarts",
        );
    }

    tokio::spawn(nightly_backups(
        Arc::clone(&state),
        config.data_dir.clone(),
        config.backup_keep,
    ));

    let app = router(Arc::clone(&state));
    let server = serve(
        listener,
        app,
        shutdown_rx.clone(),
        options.header_read_timeout,
        options.max_connections,
    );
    let task = tokio::spawn(serve_with_grace(server, shutdown_rx, SHUTDOWN_GRACE));
    Ok(Running {
        addr,
        state,
        shutdown: shutdown_tx,
        task,
    })
}

/// Accepts connections and serves each with hyper's HTTP/1, which gives up on
/// a connection whose headers don't arrive within `header_read_timeout`, so a
/// slow client can't hold it open; `axum::serve` sets no such timer. At most
/// `max_connections` are served at once; more wait to be accepted. When `stop`
/// fires, it stops accepting and asks each connection to finish its response.
async fn serve(
    listener: tokio::net::TcpListener,
    app: Router,
    mut stop: watch::Receiver<bool>,
    header_read_timeout: Duration,
    max_connections: usize,
) -> std::io::Result<()> {
    let permits = Arc::new(tokio::sync::Semaphore::new(max_connections));
    let mut connections = tokio::task::JoinSet::new();
    loop {
        let permit = tokio::select! {
            permit = Arc::clone(&permits).acquire_owned() => permit.expect("the semaphore stays open"),
            () = stopped(&mut stop) => break,
        };
        let (stream, peer) = tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok(accepted) => accepted,
                Err(_) => {
                    // Out of file descriptors and the like: wait a moment
                    // rather than spin.
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            },
            () = stopped(&mut stop) => break,
        };
        let _ = stream.set_nodelay(true);
        let service = hyper_util::service::TowerToHyperService::new(
            app.clone()
                .layer(axum::Extension(axum::extract::ConnectInfo(peer))),
        );
        let mut stop = stop.clone();
        connections.spawn(async move {
            let _permit = permit;
            let connection = hyper::server::conn::http1::Builder::new()
                .timer(hyper_util::rt::TokioTimer::new())
                .header_read_timeout(header_read_timeout)
                .serve_connection(hyper_util::rt::TokioIo::new(stream), service);
            tokio::pin!(connection);
            tokio::select! {
                _ = connection.as_mut() => {}
                () = stopped(&mut stop) => {
                    connection.as_mut().graceful_shutdown();
                    let _ = connection.await;
                }
            }
        });
        while connections.try_join_next().is_some() {}
    }
    while connections.join_next().await.is_some() {}
    Ok(())
}

/// Waits until `stop` fires, or its sender is gone.
async fn stopped(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|stopped| *stopped).await;
}

/// Runs `server` until it ends, but no longer than `grace` after `stop`
/// fires: a client that stops reading its stream can hold a graceful shutdown
/// open, and `SIGTERM` must still stop the service.
pub async fn serve_with_grace<F>(
    server: F,
    mut stop: watch::Receiver<bool>,
    grace: Duration,
) -> std::io::Result<()>
where
    F: std::future::Future<Output = std::io::Result<()>>,
{
    let deadline = async move {
        if stop.wait_for(|stopped| *stopped).await.is_err() {
            std::future::pending::<()>().await;
        }
        tokio::time::sleep(grace).await;
    };
    tokio::select! {
        result = server => result,
        () = deadline => Ok(()),
    }
}

/// The service's routes and middleware.
pub fn router(state: Arc<AppState>) -> Router {
    let bounded = Router::new()
        .route("/healthz", get(healthz))
        .route("/style.css", get(web::stylesheet))
        .route("/sign-in", get(web::sign_in_page).post(web::sign_in))
        .route("/sign-out", post(web::sign_out))
        .route("/", get(web::overview))
        .route("/machines", get(web::machines_page).post(web::add_machine))
        .route("/machines/{id}/token", post(web::new_token))
        .route(
            "/machines/{id}/remove",
            get(web::remove_page).post(web::remove_machine),
        )
        .route("/connect", get(web::connect_page))
        .route("/v1/connect", post(api::connect))
        .route("/v1/hello", get(api::hello))
        .route(
            "/v1/ops",
            post(api::send_ops)
                .get(api::catch_up)
                // A send may hold up to 100 operations of up to 256 KiB each,
                // within 2 MiB in all; every other request keeps the smaller
                // limit.
                .layer(DefaultBodyLimit::max(ops::MAX_SEND_BYTES)),
        )
        .route("/v1/cursor", post(api::cursor))
        .route("/v1/replaced", post(api::replaced))
        .fallback(web::not_found)
        .layer(middleware::from_fn(timeout));
    Router::new()
        .route("/v1/stream", get(api::stream))
        .merge(bounded)
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn(security_headers))
        .layer(middleware::from_fn_with_state(
            Arc::clone(&state),
            log_requests,
        ))
        .with_state(state)
}

async fn healthz(State(state): State<Arc<AppState>>) -> Response {
    if state.store.healthy() {
        (StatusCode::OK, "ok").into_response()
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, "unavailable").into_response()
    }
}

async fn timeout(request: Request, next: Next) -> Response {
    match tokio::time::timeout(REQUEST_TIMEOUT, next.run(request)).await {
        Ok(response) => response,
        Err(_) => (StatusCode::REQUEST_TIMEOUT, "The request took too long.").into_response(),
    }
}

async fn security_headers(request: Request, next: Next) -> Response {
    let cacheable = request.uri().path() == "/style.css";
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_SECURITY_POLICY),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    if !cacheable && !headers.contains_key(header::CACHE_CONTROL) {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}

/// The machine a response served, for the request log.
#[derive(Clone)]
pub struct LoggedMachine(pub String);

/// What failed inside the service, for the request log only: callers, who may
/// not be signed in, get [`FAILED_MESSAGE`].
#[derive(Clone)]
pub struct LoggedError(pub String);

/// What a caller sees when something fails inside the service.
pub const FAILED_MESSAGE: &str =
    "Something failed inside the sync service. Its log, which your platform shows, says what.";

/// Logs each request's method, route, status, machine, and time: never a
/// body, a query, a header, a token, a cookie, or the secret.
async fn log_requests(
    State(state): State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Response {
    let method = request.method().clone();
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map(|path| path.as_str().to_string())
        .unwrap_or_else(|| "(no route)".to_string());
    let started = Instant::now();
    let response = next.run(request).await;
    let machine = response
        .extensions()
        .get::<LoggedMachine>()
        .map(|machine| format!(" machine={}", machine.0))
        .unwrap_or_default();
    let failure = response
        .extensions()
        .get::<LoggedError>()
        .map(|error| format!(" error={:?}", error.0))
        .unwrap_or_default();
    state.log(&format!(
        "{method} {route} {}{machine} {}ms{failure}",
        response.status().as_u16(),
        started.elapsed().as_millis()
    ));
    response
}

/// The client's address: the connection's, or, with `trust_proxy` and only
/// when the connection comes from a private or loopback address, as a reverse
/// proxy on Docker's network does, the last address in `X-Forwarded-For`,
/// the one that proxy added. A client reaching the service from a public
/// address can't choose the address it's counted under.
pub fn client_ip(trust_proxy: bool, headers: &axum::http::HeaderMap, peer: SocketAddr) -> IpAddr {
    let peer_ip = peer.ip().to_canonical();
    if trust_proxy
        && is_private(peer_ip)
        && let Some(forwarded) = headers
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(','))
            .map(str::trim)
            .rfind(|value| !value.is_empty())
        && let Ok(ip) = forwarded.parse::<IpAddr>()
    {
        return ip.to_canonical();
    }
    peer_ip
}

/// The key a client's rate limits count under: its IPv4 address, or its
/// IPv6 address's /64, since one client usually holds a whole /64.
pub fn rate_key(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(ip) => ip.to_string(),
        IpAddr::V6(ip) => {
            let s = ip.segments();
            format!("{:x}:{:x}:{:x}:{:x}::/64", s[0], s[1], s[2], s[3])
        }
    }
}

fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

/// Refuses a data folder the service can't write, with the fix.
fn check_data_dir(dir: &Path) -> Result<(), StartError> {
    let refuse = |error: std::io::Error| {
        StartError(format!(
            "orcnotes-sync can't write its data folder {}: {error}. Make the folder writable by the user the service runs as; in the image that user is 65532, so run `chown -R 65532:65532` on the volume's folder, or set {} to a folder it can write.",
            dir.display(),
            config::DATA_DIR
        ))
    };
    std::fs::create_dir_all(dir).map_err(refuse)?;
    let probe = dir.join(".orcnotes-sync-write-check");
    std::fs::write(&probe, b"").map_err(refuse)?;
    std::fs::remove_file(&probe).map_err(refuse)?;
    Ok(())
}

async fn nightly_backups(state: Arc<AppState>, data_dir: std::path::PathBuf, keep: usize) {
    let mut stop = state.shutdown.clone();
    loop {
        let now = state.clock.now();
        let next = backup::next_run(now);
        let wait = (next - now).try_into().unwrap_or(Duration::from_secs(60));
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            () = stopped(&mut stop) => return,
        }
        match backup::run(&state.store, &data_dir, keep, state.clock.now()) {
            Ok(path) => state.log(&format!("backup written to {}", path.display())),
            Err(error) => state.log(&format!("backup failed: {error}")),
        }
    }
}
