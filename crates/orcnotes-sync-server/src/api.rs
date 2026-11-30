//! The machine API under `/v1/`: connect, hello, and the live stream
//! ([ADR 0016](../../../docs/adr/0016-sync-transport.md)). Operations come in
//! phase 3.

use crate::live::OpenError;
use crate::store::Machine;
use crate::{AppState, LoggedMachine, VERSION, clock, secrets};
use axum::Json;
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;

/// The header a machine sends its Orc Notes version in.
pub const VERSION_HEADER: &str = "orcnotes-version";

/// A JSON error with a stable code.
pub fn error(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(serde_json::json!({"error": {"code": code, "message": message}})),
    )
        .into_response()
}

fn rate_limited(code: &str, message: &str, retry_after: u64) -> Response {
    let mut response = error(StatusCode::TOO_MANY_REQUESTS, code, message);
    response.headers_mut().insert(
        header::RETRY_AFTER,
        HeaderValue::from_str(&retry_after.to_string()).expect("a number is a header value"),
    );
    response
}

/// A failure inside the service. The caller gets a fixed message; the
/// details go only to the service's log.
fn store_failed(error: impl std::fmt::Display) -> Response {
    let mut response = self::error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "SERVICE_ERROR",
        crate::FAILED_MESSAGE,
    );
    response
        .extensions_mut()
        .insert(crate::LoggedError(error.to_string()));
    response
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
}

/// The version a machine sent, if it's a plausible version string. Anything
/// else is refused.
fn version(headers: &HeaderMap) -> Result<Option<String>, Response> {
    let Some(value) = headers.get(VERSION_HEADER) else {
        return Ok(None);
    };
    let text = value.to_str().unwrap_or_default();
    let valid = !text.is_empty()
        && text.len() <= 32
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'));
    if valid {
        Ok(Some(text.to_string()))
    } else {
        Err(error(
            StatusCode::BAD_REQUEST,
            "INVALID_VERSION",
            "The Orcnotes-Version header must be a version such as 0.4.0.",
        ))
    }
}

fn token_unknown() -> Response {
    error(
        StatusCode::UNAUTHORIZED,
        "TOKEN_INVALID",
        "This machine token isn't known to the service. It may have been replaced by a newer connect; connect the machine again with a new connect token from the web UI.",
    )
}

fn removed() -> Response {
    error(
        StatusCode::FORBIDDEN,
        "MACHINE_REMOVED",
        "This machine was removed in the web UI. Add it again there and connect with the new connect token.",
    )
}

/// Finds the machine a request's token belongs to, applies its rate limit,
/// and records the request.
fn authenticate(state: &AppState, headers: &HeaderMap) -> Result<Machine, Response> {
    let version = version(headers)?;
    let Some(token) = bearer(headers).filter(|token| token.starts_with(secrets::MACHINE_PREFIX))
    else {
        return Err(error(
            StatusCode::UNAUTHORIZED,
            "TOKEN_INVALID",
            "Send this machine's token as `Authorization: Bearer ocs_machine_…`.",
        ));
    };
    let machine = match state.store.machine_by_token(&secrets::hash(token)) {
        Ok(Some(machine)) => machine,
        Ok(None) => return Err(token_unknown()),
        Err(failure) => return Err(store_failed(failure)),
    };
    if machine.removed_at.is_some() {
        return Err(removed());
    }
    let now = state.clock.now();
    if let Err(wait) = state.machine_requests.check(&machine.uid, now) {
        return Err(rate_limited(
            "RATE_LIMITED",
            "This machine is sending too many requests. Wait and try again.",
            wait,
        ));
    }
    state
        .store
        .touch(machine.id, version.as_deref(), now)
        .map_err(store_failed)?;
    Ok(machine)
}

#[derive(Serialize)]
struct ServiceView {
    id: String,
    version: &'static str,
    time: String,
}

#[derive(Serialize)]
struct MachineView {
    id: String,
    name: String,
    slot: u8,
    version: Option<String>,
    /// `live`, `seen`, or `never_connected`.
    status: &'static str,
    last_seen: Option<String>,
    this: bool,
}

#[derive(Serialize)]
struct ThisMachine {
    id: String,
    name: String,
    slot: u8,
}

#[derive(Serialize)]
struct Hello {
    service: ServiceView,
    machine: ThisMachine,
    machines: Vec<MachineView>,
}

#[derive(Serialize)]
struct Connected {
    service: ServiceView,
    machine: ThisMachine,
    /// The machine token, returned only here, once.
    token: String,
    machines: Vec<MachineView>,
}

/// A machine's status: Live while it holds a stream open, otherwise Seen
/// once it has connected, or Never connected.
pub fn status(state: &AppState, machine: &Machine) -> &'static str {
    if state.live.is_live(machine.id) {
        "live"
    } else if machine.connected_at.is_some() {
        "seen"
    } else {
        "never_connected"
    }
}

fn service_view(state: &AppState) -> Result<ServiceView, Response> {
    Ok(ServiceView {
        id: state.store.service_id().map_err(store_failed)?,
        version: VERSION,
        time: clock::format(state.clock.now()),
    })
}

fn machine_views(state: &AppState, this: &Machine) -> Result<Vec<MachineView>, Response> {
    Ok(state
        .store
        .machines()
        .map_err(store_failed)?
        .into_iter()
        .map(|machine| MachineView {
            status: status(state, &machine),
            this: machine.id == this.id,
            id: machine.uid,
            name: machine.name,
            slot: machine.slot,
            version: machine.version,
            last_seen: machine.last_seen_at,
        })
        .collect())
}

fn this_machine(machine: &Machine) -> ThisMachine {
    ThisMachine {
        id: machine.uid.clone(),
        name: machine.name.clone(),
        slot: machine.slot,
    }
}

fn tagged(machine: &Machine, response: impl IntoResponse) -> Response {
    let mut response = response.into_response();
    response
        .extensions_mut()
        .insert(LoggedMachine(machine.uid.clone()));
    response
}

/// `POST /v1/connect`: swaps a one-time connect token for this machine's own
/// token.
pub async fn connect(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let ip = crate::client_ip(state.trust_proxy, &headers, peer);
    let address = ip.to_string();
    let now = state.clock.now();
    if let Err(wait) = state.connects.check(&crate::rate_key(ip), now) {
        return rate_limited(
            "RATE_LIMITED",
            "Too many connects from this address. Wait and try again.",
            wait,
        );
    }
    let version = match version(&headers) {
        Ok(version) => version,
        Err(response) => return response,
    };
    let invalid = || {
        error(
            StatusCode::UNAUTHORIZED,
            "CONNECT_TOKEN_INVALID",
            "This connect token isn't valid: it was already used, replaced, is more than an hour old, or its machine was removed. Make a new connect token for the machine in the web UI.",
        )
    };
    let Some(token) = bearer(&headers).filter(|token| token.starts_with(secrets::CONNECT_PREFIX))
    else {
        return invalid();
    };
    let (machine, machine_token) =
        match state
            .store
            .connect(&secrets::hash(token), version.as_deref(), &address, now)
        {
            Ok(Some(connected)) => connected,
            Ok(None) => return invalid(),
            Err(failure) => return store_failed(failure),
        };
    // The machine's old token stopped working with the swap; streams opened
    // with it end too, so a leaked token loses its live feed and the
    // machine's stream slots are free for its new token.
    state.live.close_machine(machine.id);
    state.live.notify();
    state.log(&format!("machine {} connected", machine.uid));
    let body = match (service_view(&state), machine_views(&state, &machine)) {
        (Ok(service), Ok(machines)) => Connected {
            service,
            machine: this_machine(&machine),
            token: machine_token,
            machines,
        },
        (Err(response), _) | (_, Err(response)) => return response,
    };
    tagged(&machine, Json(body))
}

/// `GET /v1/hello`: the service, this machine, and every machine's status.
pub async fn hello(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let machine = match authenticate(&state, &headers) {
        Ok(machine) => machine,
        Err(response) => return response,
    };
    match hello_body(&state, &machine) {
        Ok(body) => tagged(&machine, Json(body)),
        Err(response) => response,
    }
}

fn hello_body(state: &AppState, machine: &Machine) -> Result<Hello, Response> {
    Ok(Hello {
        service: service_view(state)?,
        machine: this_machine(machine),
        machines: machine_views(state, machine)?,
    })
}

/// `GET /v1/stream`: the live stream. It sends `hello`, then `machines`
/// whenever a machine is added, removed, connects, goes live, or drops, with
/// keep-alives between. It ends when the machine is removed or the service
/// stops.
pub async fn stream(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let machine = match authenticate(&state, &headers) {
        Ok(machine) => machine,
        Err(response) => return response,
    };
    if let Some(hook) = &state.before_stream_registers {
        hook(&state, &machine);
    }
    let changes = state.live.subscribe();
    let guard = match state.live.open(machine.id) {
        Ok(guard) => guard,
        Err(OpenError::MachineLimit) => {
            return rate_limited(
                "STREAM_LIMIT",
                "This machine already holds as many live streams as it may. Close one and try again.",
                5,
            );
        }
        Err(OpenError::ServiceLimit) => {
            return rate_limited(
                "STREAM_LIMIT",
                "The service holds as many live streams as it may. Try again later.",
                30,
            );
        }
    };
    // A removal or a new connect that committed after `authenticate` closed
    // the machine's streams before this one registered, so look the token up
    // again now that it has: a stream must never outlive its token.
    let token_hash = bearer(&headers).map(secrets::hash).unwrap_or_default();
    match state.store.machine_by_token(&token_hash) {
        Ok(Some(current)) if current.removed_at.is_some() => {
            drop(guard);
            return removed();
        }
        Ok(Some(current)) if current.id == machine.id => {}
        Ok(_) => {
            drop(guard);
            return token_unknown();
        }
        Err(failure) => {
            drop(guard);
            return store_failed(failure);
        }
    }
    let first = match hello_body(&state, &machine).and_then(|body| {
        Event::default()
            .event("hello")
            .json_data(body)
            .map_err(store_failed)
    }) {
        Ok(event) => event,
        Err(response) => return response,
    };

    struct Feed {
        state: Arc<AppState>,
        machine: Machine,
        changes: tokio::sync::broadcast::Receiver<()>,
        guard: crate::live::StreamGuard,
        shutdown: tokio::sync::watch::Receiver<bool>,
        first: Option<Event>,
    }
    // A machine was last seen when its stream ended, not when it opened, so
    // an app that held its stream for days and dropped a minute ago shows
    // Seen a minute ago. This runs before the guard drops, so the `machines`
    // event the drop sends already carries the new time.
    impl Drop for Feed {
        fn drop(&mut self) {
            let now = self.state.clock.now();
            if let Err(error) = self.state.store.touch(self.machine.id, None, now) {
                self.state
                    .log(&format!("couldn't record when a stream ended: {error}"));
            }
        }
    }
    let feed = Feed {
        shutdown: state.shutdown.clone(),
        state: Arc::clone(&state),
        machine: machine.clone(),
        changes,
        guard,
        first: Some(first),
    };
    let events = futures_util::stream::unfold(feed, |mut feed| async move {
        if let Some(first) = feed.first.take() {
            return Some((Ok::<Event, Infallible>(first), feed));
        }
        loop {
            if *feed.guard.closed.borrow() || *feed.shutdown.borrow() {
                return None;
            }
            tokio::select! {
                changed = feed.changes.recv() => {
                    if let Err(tokio::sync::broadcast::error::RecvError::Closed) = changed {
                        return None;
                    }
                    let machines = machine_views(&feed.state, &feed.machine).ok()?;
                    let event = Event::default().event("machines").json_data(machines).ok()?;
                    return Some((Ok(event), feed));
                }
                closed = feed.guard.closed.changed() => {
                    if closed.is_err() {
                        return None;
                    }
                }
                stopped = feed.shutdown.changed() => {
                    if stopped.is_err() {
                        return None;
                    }
                }
            }
        }
    });
    let mut response = Sse::new(events)
        .keep_alive(KeepAlive::new().interval(state.keep_alive))
        .into_response();
    response
        .headers_mut()
        .insert("x-accel-buffering", HeaderValue::from_static("no"));
    tagged(&machine, response)
}
