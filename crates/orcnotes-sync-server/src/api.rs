//! The machine API under `/v1/`: connect, hello, the live stream, and
//! operations: sending them, catching up, and reporting a cursor
//! ([ADR 0016](../../../docs/adr/0016-sync-transport.md),
//! [ADR 0017](../../../docs/adr/0017-sync-service-stores-and-relays.md)).

use crate::live::OpenError;
use crate::store::Machine;
use crate::{AppState, LoggedMachine, VERSION, clock, secrets};
use axum::Json;
use axum::extract::{ConnectInfo, Query, State};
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

/// A refusal of an operation, a send, or a cursor, as JSON.
fn refused(refusal: crate::ops::Refusal) -> Response {
    let mut body = serde_json::json!({"error": {"code": refusal.code, "message": refusal.message}});
    if let Some(details) = refusal.details {
        body["error"]["details"] = details;
    }
    (refusal.status, Json(body)).into_response()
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
    // The machine's clock, when it sent it, for the web UI's warning; a
    // 0.4.0 machine sends none.
    if let Some(theirs) = headers
        .get(crate::api::TIME_HEADER)
        .and_then(|value| value.to_str().ok())
        .and_then(clock::parse)
    {
        state
            .skews
            .lock()
            .expect("the skews lock")
            .insert(machine.id, (theirs - now).whole_seconds());
    }
    Ok(machine)
}

/// The header a machine sends its clock in.
pub const TIME_HEADER: &str = "orcnotes-time";

/// How far a machine's clock may be off the service's before the web UI
/// warns.
pub const SKEW_WARNING_SECONDS: i64 = 60;

#[derive(Serialize)]
struct ServiceView {
    id: String,
    version: &'static str,
    time: String,
    /// The last operation's `seq`, or 0 before the first.
    last_seq: i64,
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
    /// The highest `machine_seq` the service holds of this machine, so a
    /// machine can tell the service lost what it sent, as after a restore
    /// from a backup (review round 2 of PR #101).
    machine_seq: i64,
}

#[derive(Serialize)]
struct Hello {
    service: ServiceView,
    machine: ThisMachine,
    machines: Vec<MachineView>,
    /// Whether this service drops the changes a newer full copy replaces
    /// when a machine asks with `POST /v1/replaced` (prune-old-work FR-003).
    drops_replaced: bool,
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
        last_seq: state.store.last_seq().map_err(store_failed)?,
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

fn this_machine(state: &AppState, machine: &Machine) -> Result<ThisMachine, Response> {
    Ok(ThisMachine {
        id: machine.uid.clone(),
        name: machine.name.clone(),
        slot: machine.slot,
        machine_seq: state
            .store
            .last_machine_seq(machine.id)
            .map_err(store_failed)?,
    })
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
            machine: match this_machine(&state, &machine) {
                Ok(this) => this,
                Err(response) => return response,
            },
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
        machine: this_machine(state, machine)?,
        machines: machine_views(state, machine)?,
        drops_replaced: true,
    })
}

/// `GET /v1/stream`'s query: the `seq` to relay operations after, for a
/// client that can't send `Last-Event-ID`.
#[derive(serde::Deserialize)]
pub struct StreamQuery {
    after: Option<i64>,
}

/// The `seq` a stream relays operations after: `Last-Event-ID`, or `?after=`.
/// `None` relays none, as a 0.4.0 machine, which asks for neither, expects.
fn relay_after(headers: &HeaderMap, query: &StreamQuery) -> Option<i64> {
    headers
        .get("last-event-id")
        .and_then(|value| value.to_str().ok())
        .and_then(|text| text.trim().parse::<i64>().ok())
        .or(query.after)
        .map(|after| after.max(0))
}

/// `GET /v1/stream`: the live stream. It sends `hello`, then `machines`
/// whenever a machine is added, removed, connects, goes live, or drops, with
/// keep-alives between. A client that asks with `Last-Event-ID` or `?after=`
/// also gets every operation after that `seq` as an `op` event whose ID is its
/// `seq`, then each new one as it's stored. It ends when the machine is
/// removed or the service stops.
pub async fn stream(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<StreamQuery>,
) -> Response {
    let after = relay_after(&headers, &query);
    let machine = match authenticate(&state, &headers) {
        Ok(machine) => machine,
        Err(response) => return response,
    };
    if let Some(hook) = &state.before_stream_registers {
        hook(&state, &machine);
    }
    let changes = state.live.subscribe();
    let new_ops = state.live.subscribe_ops();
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
        new_ops: tokio::sync::broadcast::Receiver<()>,
        guard: crate::live::StreamGuard,
        shutdown: tokio::sync::watch::Receiver<bool>,
        first: Option<Event>,
        /// The last `seq` relayed, for a stream that relays operations.
        after: Option<i64>,
        /// Whether operations may wait to be relayed.
        behind: bool,
        pending: std::collections::VecDeque<Event>,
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
        new_ops,
        guard,
        first: Some(first),
        behind: after.is_some(),
        after,
        pending: std::collections::VecDeque::new(),
    };
    let events = futures_util::stream::unfold(feed, |mut feed| async move {
        if let Some(first) = feed.first.take() {
            return Some((Ok::<Event, Infallible>(first), feed));
        }
        loop {
            if *feed.guard.closed.borrow() || *feed.shutdown.borrow() {
                return None;
            }
            if let Some(event) = feed.pending.pop_front() {
                return Some((Ok(event), feed));
            }
            if let (true, Some(after)) = (feed.behind, feed.after) {
                let ops = feed
                    .state
                    .store
                    .ops_after(after, crate::ops::MAX_CATCH_UP)
                    .ok()?;
                feed.behind = ops.len() as i64 == crate::ops::MAX_CATCH_UP;
                for op in ops {
                    feed.after = Some(op.seq);
                    let id = op.seq.to_string();
                    let event = Event::default()
                        .event("op")
                        .id(id)
                        .json_data(Relayed::of(op))
                        .ok()?;
                    feed.pending.push_back(event);
                }
                continue;
            }
            tokio::select! {
                stored = feed.new_ops.recv() => {
                    if let Err(tokio::sync::broadcast::error::RecvError::Closed) = stored {
                        return None;
                    }
                    feed.behind = feed.after.is_some();
                }
                changed = feed.changes.recv() => {
                    if let Err(tokio::sync::broadcast::error::RecvError::Closed) = changed {
                        return None;
                    }
                    // The last operation's seq, read before the list, as
                    // hello reads it: a client judges a machine the list
                    // doesn't name, whose operations it holds go no
                    // further, as removed (review of PR #142, M1).
                    let last_seq = feed.state.store.last_seq().ok()?;
                    let machines = machine_views(&feed.state, &feed.machine).ok()?;
                    // `machines` stays the bare list a 0.5.0 client reads;
                    // `machines_at` follows with the seq, and a client that
                    // doesn't know it ignores it.
                    let listed = Event::default()
                        .event("machines_at")
                        .json_data(serde_json::json!({"last_seq": last_seq, "machines": &machines}))
                        .ok()?;
                    feed.pending.push_back(listed);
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

#[derive(Serialize)]
struct SentOp {
    op: String,
    seq: i64,
}

#[derive(Serialize)]
struct Sent {
    ops: Vec<SentOp>,
    service: ServiceView,
}

/// `POST /v1/ops`: stores up to 100 of this machine's operations, oldest
/// first, and wakes every stream that relays them. A repeat gets the same
/// `seq`; a refused send stores none of it.
pub async fn send_ops(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    request: axum::extract::Request,
) -> Response {
    // The token first, so nobody without one makes the service read up to
    // 2 MiB (review B L1 of PR #101).
    let machine = match authenticate(&state, &headers) {
        Ok(machine) => machine,
        Err(response) => return response,
    };
    let body = match axum::body::to_bytes(request.into_body(), crate::ops::MAX_SEND_BYTES).await {
        Ok(body) => body,
        Err(_) => {
            return tagged(
                &machine,
                error(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "SEND_TOO_LARGE",
                    "A send may be at most 2 MiB; send fewer operations at once.",
                ),
            );
        }
    };
    let ops = match crate::ops::read_send(&body, &machine.uid) {
        Ok(ops) => ops,
        Err(refusal) => return tagged(&machine, refused(refusal)),
    };
    let (seqs, stored_any) = match state.store.store_ops(&machine, &ops, state.clock.now()) {
        Ok(Ok(stored)) => stored,
        Ok(Err(refusal)) => return tagged(&machine, refused(refusal)),
        Err(failure) => return store_failed(failure),
    };
    if stored_any {
        state.live.notify_ops();
    }
    let service = match service_view(&state) {
        Ok(service) => service,
        Err(response) => return response,
    };
    let ops = ops
        .into_iter()
        .zip(seqs)
        .map(|(op, seq)| SentOp { op: op.op, seq })
        .collect();
    tagged(&machine, Json(Sent { ops, service }))
}

/// `GET /v1/ops`'s query: the `seq` to read after, and how many at most.
#[derive(serde::Deserialize)]
pub struct CatchUp {
    #[serde(default)]
    after: i64,
    limit: Option<i64>,
}

#[derive(Serialize)]
struct Relayed {
    seq: i64,
    received_at: String,
    envelope: serde_json::Value,
}

impl Relayed {
    fn of(op: crate::store::StoredOp) -> Relayed {
        Relayed {
            seq: op.seq,
            received_at: op.received_at,
            envelope: serde_json::from_str(&op.envelope).unwrap_or(serde_json::Value::Null),
        }
    }
}

#[derive(Serialize)]
struct CaughtUp {
    ops: Vec<Relayed>,
    service: ServiceView,
}

/// `GET /v1/ops?after=N&limit=M`: up to 500 operations after `seq` `N`, in
/// order, each with its `seq` and when the service received it beside its
/// envelope as sent.
pub async fn catch_up(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<CatchUp>,
) -> Response {
    let machine = match authenticate(&state, &headers) {
        Ok(machine) => machine,
        Err(response) => return response,
    };
    let limit = query
        .limit
        .unwrap_or(crate::ops::MAX_CATCH_UP)
        .clamp(1, crate::ops::MAX_CATCH_UP);
    let ops = match state.store.ops_after(query.after, limit) {
        Ok(ops) => ops,
        Err(failure) => return store_failed(failure),
    };
    let service = match service_view(&state) {
        Ok(service) => service,
        Err(response) => return response,
    };
    tagged(
        &machine,
        Json(CaughtUp {
            ops: ops.into_iter().map(Relayed::of).collect(),
            service,
        }),
    )
}

/// `POST /v1/cursor`'s body.
#[derive(serde::Deserialize)]
pub struct Cursor {
    seq: i64,
}

/// `POST /v1/cursor`: records the last `seq` this machine applied, which the
/// web UI shows as how far behind it is.
pub async fn cursor(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let machine = match authenticate(&state, &headers) {
        Ok(machine) => machine,
        Err(response) => return response,
    };
    let Ok(Cursor { seq }) = serde_json::from_slice(&body) else {
        return tagged(
            &machine,
            error(
                StatusCode::BAD_REQUEST,
                "INVALID_REQUEST",
                "Send the cursor as a JSON object {\"seq\": N}.",
            ),
        );
    };
    match state.store.set_cursor(machine.id, seq, state.clock.now()) {
        Ok(Ok(())) => {}
        Ok(Err(refusal)) => return tagged(&machine, refused(refusal)),
        Err(failure) => return store_failed(failure),
    }
    match service_view(&state) {
        Ok(service) => tagged(
            &machine,
            Json(serde_json::json!({ "seq": seq, "service": service })),
        ),
        Err(response) => response,
    }
}

/// `POST /v1/replaced`: drops this machine's operations that the full copies
/// it names replace, and answers how many it dropped (prune-old-work FR-001,
/// ADR 0017). An ask that doesn't match what the service holds is refused
/// and drops nothing; asking again is safe.
pub async fn replaced(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let machine = match authenticate(&state, &headers) {
        Ok(machine) => machine,
        Err(response) => return response,
    };
    let asked = serde_json::from_slice(&body)
        .ok()
        .filter(|asked: &crate::ops::Replaced| !asked.copies.is_empty() || asked.machine.is_some());
    let Some(asked) = asked else {
        return tagged(
            &machine,
            error(
                StatusCode::BAD_REQUEST,
                "INVALID_REQUEST",
                "Send the copies as a JSON object {\"copies\": [{\"workspace\": ID, \"first\": N, \"last\": N}], \"machine\": {\"first\": N, \"last\": N}}, naming at least one copy or the machine share, each range in this machine's machine_seq.",
            ),
        );
    };
    let dropped = match state
        .store
        .drop_replaced(&machine, &asked, state.clock.now())
    {
        Ok(Ok(dropped)) => dropped,
        Ok(Err(refusal)) => return tagged(&machine, refused(refusal)),
        Err(failure) => return store_failed(failure),
    };
    if let Some(failure) = dropped.left_readable {
        state.log(&format!(
            "couldn't write the database afresh after a drop, so dropped text may still be readable in its files until this machine asks again or the service restarts: {failure}"
        ));
    }
    match service_view(&state) {
        Ok(service) => tagged(
            &machine,
            Json(serde_json::json!({ "dropped": dropped.operations, "service": service })),
        ),
        Err(response) => response,
    }
}
