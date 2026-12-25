//! The web UI: server-rendered pages behind the admin secret, with no
//! JavaScript ([ADR 0018](../../../docs/adr/0018-sync-machine-tokens-and-admin-secret.md)).
//! Pages show machines by name and count only, never any work.

use crate::store::{AddMachineError, Machine};
use crate::{AppState, VERSION, api, clock, secrets};
use askama::Template;
use axum::Form;
use axum::extract::{ConnectInfo, Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{Html, IntoResponse, Redirect, Response};
use serde::Deserialize;
use std::net::SocketAddr;
use std::sync::Arc;
use time::{Duration, OffsetDateTime};

/// The session cookie's name. `__Host-` makes browsers require `Secure`,
/// `Path=/`, and no `Domain`.
pub const SESSION_COOKIE: &str = "__Host-orcnotes-sync-session";
/// How long a sign-in lasts.
pub const SESSION_LIFETIME: Duration = Duration::hours(12);
/// The longest machine name, in characters.
pub const NAME_MAX_CHARS: usize = 40;

const STYLESHEET: &str = include_str!("../static/style.css");

/// A signed-in browser's session, from its cookie.
struct Admin {
    csrf: String,
    cookie_hash: String,
}

/// The CSRF token for a session, derived from its cookie so it needs no
/// storage of its own.
fn csrf_for(cookie: &str) -> String {
    secrets::hash(&format!("orcnotes-sync csrf {cookie}"))
}

fn cookie_value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
}

/// The signed-in session, or a redirect to sign-in.
fn admin(state: &AppState, headers: &HeaderMap) -> Result<Admin, Response> {
    let to_sign_in = || Redirect::to("/sign-in").into_response();
    let Some(cookie) = cookie_value(headers, SESSION_COOKIE) else {
        return Err(to_sign_in());
    };
    let cookie_hash = secrets::hash(cookie);
    match state.store.session(&cookie_hash, state.clock.now()) {
        Ok(Some(session))
            if secrets::equal(&session.secret_fingerprint, &state.secret_fingerprint) =>
        {
            Ok(Admin {
                csrf: csrf_for(cookie),
                cookie_hash,
            })
        }
        Ok(_) => Err(to_sign_in()),
        Err(error) => Err(failed(error)),
    }
}

/// The signed-in session for a form, which must carry the session's CSRF
/// token.
fn admin_form(state: &AppState, headers: &HeaderMap, csrf: &str) -> Result<Admin, Response> {
    let admin = admin(state, headers)?;
    if secrets::equal(csrf, &admin.csrf) {
        Ok(admin)
    } else {
        Err((
            StatusCode::FORBIDDEN,
            "This form is out of date or didn't come from this service. Go back, reload the page, and try again.",
        )
            .into_response())
    }
}

/// A failure inside the service. The browser gets a fixed message; the
/// details go only to the service's log.
fn failed(error: impl std::fmt::Display) -> Response {
    let mut response = (StatusCode::INTERNAL_SERVER_ERROR, crate::FAILED_MESSAGE).into_response();
    response
        .extensions_mut()
        .insert(crate::LoggedError(error.to_string()));
    response
}

fn render(template: impl Template) -> Response {
    match template.render() {
        Ok(html) => Html(html).into_response(),
        Err(error) => failed(format!("the page couldn't be rendered: {error}")),
    }
}

/// `GET /style.css`.
pub async fn stylesheet() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        STYLESHEET,
    )
        .into_response()
}

#[derive(Template)]
#[template(path = "not_found.html")]
struct NotFoundPage {
    title: &'static str,
    csrf: Option<String>,
    message: String,
}

/// Any other address.
pub async fn not_found() -> Response {
    let page = NotFoundPage {
        title: "Not found",
        csrf: None,
        message: "There's no page at this address.".into(),
    };
    (StatusCode::NOT_FOUND, render(page)).into_response()
}

// Signing in ----------------------------------------------------------------

#[derive(Template)]
#[template(path = "sign_in.html")]
struct SignInPage {
    title: &'static str,
    csrf: Option<String>,
    message: Option<String>,
}

/// `GET /sign-in`.
pub async fn sign_in_page(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if admin(&state, &headers).is_ok() {
        return Redirect::to("/").into_response();
    }
    render(SignInPage {
        title: "Sign in",
        csrf: None,
        message: None,
    })
}

#[derive(Deserialize)]
pub struct SignInForm {
    secret: String,
}

fn sign_in_refused(status: StatusCode, message: String) -> Response {
    let page = SignInPage {
        title: "Sign in",
        csrf: None,
        message: Some(message),
    };
    (status, render(page)).into_response()
}

/// `POST /sign-in`: checks the admin secret.
pub async fn sign_in(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(form): Form<SignInForm>,
) -> Response {
    let ip = crate::client_ip(state.trust_proxy, &headers, peer);
    let address = ip.to_string();
    let now = state.clock.now();
    // The secret is compared first, so the right one always signs in: the
    // rate limit is charged only for wrong tries, and someone sharing the
    // owner's address can't keep the owner out by spending it. The limit
    // stands in front of the daily count's write, not in front of guessing,
    // which the secret's 256 bits defeat (ADR 0018).
    let given = secrets::digest(&form.secret);
    if !secrets::digests_equal(&given, &state.secret_digest) {
        if let Err(wait) = state.sign_ins.check(&crate::rate_key(ip), now) {
            let mut response = sign_in_refused(
                StatusCode::TOO_MANY_REQUESTS,
                format!(
                    "That isn't the admin secret, and this address has made too many wrong tries. Wait {wait} seconds before trying again."
                ),
            );
            response.headers_mut().insert(
                header::RETRY_AFTER,
                HeaderValue::from_str(&wait.to_string()).expect("a number is a header value"),
            );
            return response;
        }
        if let Err(error) = state.store.record_wrong_sign_in(now) {
            return failed(error);
        }
        return sign_in_refused(
            StatusCode::UNAUTHORIZED,
            "That isn't the admin secret. Check ORCNOTES_SYNC_ADMIN_SECRET on the server.".into(),
        );
    }
    let cookie = secrets::random_hex();
    if let Err(error) = state.store.create_session(
        &secrets::hash(&cookie),
        &state.secret_fingerprint,
        &address,
        now,
        SESSION_LIFETIME,
    ) {
        return failed(error);
    }
    let mut response = Redirect::to("/").into_response();
    let set_cookie = format!(
        "{SESSION_COOKIE}={cookie}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age={}",
        SESSION_LIFETIME.whole_seconds()
    );
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&set_cookie).expect("a hex cookie is a header value"),
    );
    response
}

#[derive(Deserialize)]
pub struct CsrfForm {
    #[serde(default)]
    csrf: String,
}

/// `POST /sign-out`.
pub async fn sign_out(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Form(form): Form<CsrfForm>,
) -> Response {
    let admin = match admin_form(&state, &headers, &form.csrf) {
        Ok(admin) => admin,
        Err(response) => return response,
    };
    if let Err(error) = state.store.delete_session(&admin.cookie_hash) {
        return failed(error);
    }
    let mut response = Redirect::to("/sign-in").into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "{SESSION_COOKIE}=; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=0"
        ))
        .expect("a header value"),
    );
    response
}

// The overview and machines -------------------------------------------------

/// One machine as a page shows it.
pub struct MachineRow {
    pub id: String,
    pub name: String,
    pub slot: u8,
    pub status: String,
    pub status_class: &'static str,
    pub version: Option<String>,
    /// How many of the service's operations it hasn't applied, as its
    /// cursor says: "Up to date" or "N behind".
    pub received: String,
    /// A warning when its clock was more than a minute off the service's at
    /// its last request: "Clock N s ahead" or "behind".
    pub clock: Option<String>,
}

fn rows(
    state: &AppState,
    machines: Vec<Machine>,
    behind: &std::collections::HashMap<i64, i64>,
) -> Vec<MachineRow> {
    let now = state.clock.now();
    machines
        .into_iter()
        .map(|machine| {
            let (status, status_class) = match api::status(state, &machine) {
                "live" => ("Live".to_string(), "live"),
                "seen" => (
                    format!(
                        "Seen {}",
                        machine
                            .last_seen_at
                            .as_deref()
                            .map(|at| ago(at, now))
                            .unwrap_or_else(|| "before".into())
                    ),
                    "seen",
                ),
                _ => ("Never connected".to_string(), "never"),
            };
            MachineRow {
                id: machine.uid,
                name: machine.name,
                slot: machine.slot,
                status,
                status_class,
                version: machine.version,
                clock: state
                    .skews
                    .lock()
                    .expect("the skews lock")
                    .get(&machine.id)
                    .filter(|skew| skew.abs() > api::SKEW_WARNING_SECONDS)
                    .map(|skew| {
                        let way = if *skew > 0 { "ahead" } else { "behind" };
                        format!("Clock {} s {way}", skew.abs())
                    }),
                received: match behind.get(&machine.id) {
                    Some(behind) if *behind > 0 => format!("{behind} behind"),
                    _ => "Up to date".to_string(),
                },
            }
        })
        .collect()
}

/// How long ago `at` was, as a person reads it.
pub fn ago(at: &str, now: OffsetDateTime) -> String {
    let Some(at) = clock::parse(at) else {
        return at.to_string();
    };
    let seconds = (now - at).whole_seconds().max(0);
    match seconds {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", seconds / 60),
        3600..86400 => format!("{} h ago", seconds / 3600),
        _ => format!("{} d ago", seconds / 86400),
    }
}

/// How long `span` lasts from now, as a person reads it: "the next hour",
/// "the next 3 hours", or "the next 30 minutes". The page says how long a
/// token works rather than when it stops, since people read every time in
/// their own zone and the page has no script to learn it
/// (docs/product-decisions.md, "Show every time in the person's local time
/// zone").
fn for_the_next(span: time::Duration) -> String {
    let minutes = span.whole_minutes();
    match (minutes / 60, minutes % 60) {
        (1, 0) => "the next hour".into(),
        (hours, 0) => format!("the next {hours} hours"),
        _ if minutes == 1 => "the next minute".into(),
        _ => format!("the next {minutes} minutes"),
    }
}

#[derive(Template)]
#[template(path = "overview.html")]
struct OverviewPage {
    title: &'static str,
    csrf: Option<String>,
    csrf_value: String,
    actions: bool,
    machines: Vec<MachineRow>,
    workspaces: Vec<crate::store::WorkspaceCount>,
    version: &'static str,
    service_id: String,
    wrong_sign_ins: i64,
}

/// `GET /`.
pub async fn overview(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let admin = match admin(&state, &headers) {
        Ok(admin) => admin,
        Err(response) => return response,
    };
    let now = state.clock.now();
    let (machines, service_id, wrong_sign_ins, workspaces, behind) = match (
        state.store.machines(),
        state.store.service_id(),
        state.store.wrong_sign_ins(now, 7),
        state.store.workspace_counts(),
        state.store.behind(),
    ) {
        (Ok(machines), Ok(id), Ok(wrong), Ok(workspaces), Ok(behind)) => {
            (machines, id, wrong, workspaces, behind)
        }
        (Err(error), ..)
        | (_, Err(error), ..)
        | (_, _, Err(error), ..)
        | (.., Err(error), _)
        | (.., Err(error)) => return failed(error),
    };
    render(OverviewPage {
        title: "Overview",
        csrf_value: admin.csrf.clone(),
        csrf: Some(admin.csrf),
        actions: false,
        machines: rows(&state, machines, &behind),
        workspaces,
        version: VERSION,
        service_id,
        wrong_sign_ins,
    })
}

#[derive(Template)]
#[template(path = "machines.html")]
struct MachinesPage {
    title: &'static str,
    csrf: Option<String>,
    csrf_value: String,
    actions: bool,
    machines: Vec<MachineRow>,
    message: Option<String>,
    name: String,
}

fn machines_page_with(
    state: &AppState,
    admin: Admin,
    message: Option<String>,
    name: String,
) -> Response {
    let (machines, behind) = match (state.store.machines(), state.store.behind()) {
        (Ok(machines), Ok(behind)) => (machines, behind),
        (Err(error), _) | (_, Err(error)) => return failed(error),
    };
    render(MachinesPage {
        title: "Machines",
        csrf_value: admin.csrf.clone(),
        csrf: Some(admin.csrf),
        actions: true,
        machines: rows(state, machines, &behind),
        message,
        name,
    })
}

/// `GET /machines`.
pub async fn machines_page(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    match admin(&state, &headers) {
        Ok(admin) => machines_page_with(&state, admin, None, String::new()),
        Err(response) => response,
    }
}

#[derive(Deserialize)]
pub struct AddMachineForm {
    #[serde(default)]
    csrf: String,
    #[serde(default)]
    name: String,
}

/// Checks a machine's name: 1 to 40 characters after trimming, none of them
/// control characters.
pub fn check_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the machine a name, such as MacBook.".into());
    }
    if name.chars().count() > NAME_MAX_CHARS {
        return Err(format!(
            "A machine's name is at most {NAME_MAX_CHARS} characters."
        ));
    }
    if name.chars().any(char::is_control) {
        return Err("A machine's name can't hold control characters such as line breaks.".into());
    }
    Ok(name.to_string())
}

#[derive(Template)]
#[template(path = "token.html")]
struct TokenPage {
    title: &'static str,
    csrf: Option<String>,
    machine: String,
    token: String,
    valid_for: String,
    public_url: String,
}

fn token_page(state: &AppState, admin: Admin, machine: &Machine, token: String) -> Response {
    render(TokenPage {
        title: "Connect token",
        csrf: Some(admin.csrf),
        machine: machine.name.clone(),
        token,
        valid_for: for_the_next(crate::store::CONNECT_TOKEN_LIFETIME),
        public_url: state.public_url.clone(),
    })
}

/// `POST /machines`: adds a machine and shows its connect token once.
pub async fn add_machine(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Form(form): Form<AddMachineForm>,
) -> Response {
    let admin = match admin_form(&state, &headers, &form.csrf) {
        Ok(admin) => admin,
        Err(response) => return response,
    };
    let name = match check_name(&form.name) {
        Ok(name) => name,
        Err(message) => {
            let page = machines_page_with(&state, admin, Some(message), form.name);
            return (StatusCode::UNPROCESSABLE_ENTITY, page).into_response();
        }
    };
    match state.store.add_machine(&name, state.clock.now()) {
        Ok(Ok((machine, token))) => {
            state.live.notify();
            state.log(&format!("machine {} added", machine.uid));
            token_page(&state, admin, &machine, token)
        }
        Ok(Err(reason)) => {
            let message = match reason {
                AddMachineError::NameTaken => {
                    format!("A machine named {name} is already added. Choose another name.")
                }
                AddMachineError::NoFreeSlot => {
                    "All nine slots are in use. Remove a machine before adding another.".into()
                }
            };
            let page = machines_page_with(&state, admin, Some(message), name);
            (StatusCode::CONFLICT, page).into_response()
        }
        Err(error) => failed(error),
    }
}

fn no_machine() -> Response {
    let page = NotFoundPage {
        title: "Not found",
        csrf: None,
        message: "There's no such machine. It may have been removed.".into(),
    };
    (StatusCode::NOT_FOUND, render(page)).into_response()
}

/// `POST /machines/{id}/token`: a new connect token, replacing an unused one.
pub async fn new_token(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Form(form): Form<CsrfForm>,
) -> Response {
    let admin = match admin_form(&state, &headers, &form.csrf) {
        Ok(admin) => admin,
        Err(response) => return response,
    };
    match state.store.issue_connect_token(&id, state.clock.now()) {
        Ok(Some((machine, token))) => token_page(&state, admin, &machine, token),
        Ok(None) => no_machine(),
        Err(error) => failed(error),
    }
}

#[derive(Template)]
#[template(path = "remove.html")]
struct RemovePage {
    title: &'static str,
    csrf: Option<String>,
    csrf_value: String,
    id: String,
    machine: String,
    slot: u8,
}

/// `GET /machines/{id}/remove`: asks before removing.
pub async fn remove_page(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let admin = match admin(&state, &headers) {
        Ok(admin) => admin,
        Err(response) => return response,
    };
    match state.store.live_machine(&id) {
        Ok(Some(machine)) => render(RemovePage {
            title: "Remove a machine",
            csrf_value: admin.csrf.clone(),
            csrf: Some(admin.csrf),
            id: machine.uid,
            machine: machine.name,
            slot: machine.slot,
        }),
        Ok(None) => no_machine(),
        Err(error) => failed(error),
    }
}

/// `POST /machines/{id}/remove`: stops the machine's token and closes its
/// streams.
pub async fn remove_machine(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Form(form): Form<CsrfForm>,
) -> Response {
    if let Err(response) = admin_form(&state, &headers, &form.csrf) {
        return response;
    }
    match state.store.remove_machine(&id, state.clock.now()) {
        Ok(Some(machine)) => {
            state.live.close_machine(machine.id);
            state.live.notify();
            state.log(&format!("machine {} removed", machine.uid));
            Redirect::to("/machines").into_response()
        }
        Ok(None) => no_machine(),
        Err(error) => failed(error),
    }
}

#[derive(Template)]
#[template(path = "connect.html")]
struct ConnectPage {
    title: &'static str,
    csrf: Option<String>,
    public_url: String,
}

/// `GET /connect`: how to connect a machine.
pub async fn connect_page(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    match admin(&state, &headers) {
        Ok(admin) => render(ConnectPage {
            title: "Connect a machine",
            csrf: Some(admin.csrf),
            public_url: state.public_url.clone(),
        }),
        Err(response) => response,
    }
}
