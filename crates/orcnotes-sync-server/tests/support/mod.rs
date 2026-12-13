//! Shared helpers for the sync service's tests: each test starts the service
//! in process on a random port, with a temporary data folder, a secret made
//! at runtime, a clock it can move forward, and its log captured.
#![allow(dead_code)]

use orcnotes_sync_server::clock::ShiftedClock;
use orcnotes_sync_server::config::Config;
use orcnotes_sync_server::secrets;
use orcnotes_sync_server::{Options, Running};
use reqwest::header::HeaderMap;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::TempDir;

/// The public address the tests' services give machines.
pub const PUBLIC_URL: &str = "https://sync.example.test";

/// A running service and what a test needs to reach it.
pub struct TestService {
    pub running: Option<Running>,
    pub base: String,
    pub secret: String,
    pub clock: Arc<ShiftedClock>,
    pub log: Arc<Mutex<Vec<String>>>,
    pub client: reqwest::Client,
    pub data: TempDir,
    trust_proxy: bool,
}

/// How a test's service starts.
#[derive(Default)]
pub struct Setup {
    pub trust_proxy: bool,
    pub before_stream_registers: Option<orcnotes_sync_server::StreamHook>,
    pub header_read_timeout: Option<Duration>,
    pub max_connections: Option<usize>,
}

impl TestService {
    pub async fn start() -> TestService {
        TestService::start_with(Setup::default()).await
    }

    pub async fn start_with(setup: Setup) -> TestService {
        let data = TempDir::new().expect("a temporary data folder");
        let secret = secrets::random_hex();
        let clock = Arc::new(ShiftedClock::default());
        let log = Arc::new(Mutex::new(Vec::new()));
        let trust_proxy = setup.trust_proxy;
        let running = run(&data, &secret, &clock, &log, setup).await;
        TestService {
            base: format!("http://{}", running.addr),
            running: Some(running),
            secret,
            clock,
            log,
            client: client(),
            data,
            trust_proxy,
        }
    }

    /// Stops the service and starts it again on the same data folder with
    /// the same secret.
    pub async fn restart(&mut self) {
        let secret = self.secret.clone();
        self.restart_with_secret(secret).await;
    }

    /// Stops the service and starts it again on the same data folder with
    /// another secret.
    pub async fn restart_with_secret(&mut self, secret: String) {
        if let Some(running) = self.running.take() {
            running.stop().await.expect("the service stops");
        }
        let setup = Setup {
            trust_proxy: self.trust_proxy,
            ..Setup::default()
        };
        let running = run(&self.data, &secret, &self.clock, &self.log, setup).await;
        self.base = format!("http://{}", running.addr);
        self.running = Some(running);
        self.secret = secret;
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    pub fn running(&self) -> &Running {
        self.running.as_ref().expect("the service is running")
    }

    /// Every log line so far, joined.
    pub fn log_text(&self) -> String {
        self.log.lock().expect("log lock").join("\n")
    }

    pub async fn get(&self, path: &str, cookie: Option<&str>) -> Reply {
        let mut request = self.client.get(self.url(path));
        if let Some(cookie) = cookie {
            request = request.header("cookie", session_cookie(cookie));
        }
        Reply::read(request.send().await.expect("the service answers")).await
    }

    pub async fn post_form(
        &self,
        path: &str,
        cookie: Option<&str>,
        fields: &[(&str, &str)],
    ) -> Reply {
        self.post_form_from(path, cookie, fields, None).await
    }

    /// Posts a form, as from `forwarded_for` when given (the service trusts it
    /// only with `ORCNOTES_SYNC_TRUST_PROXY`).
    pub async fn post_form_from(
        &self,
        path: &str,
        cookie: Option<&str>,
        fields: &[(&str, &str)],
        forwarded_for: Option<&str>,
    ) -> Reply {
        let body = fields
            .iter()
            .map(|(key, value)| format!("{}={}", encode(key), encode(value)))
            .collect::<Vec<_>>()
            .join("&");
        let mut request = self
            .client
            .post(self.url(path))
            .header("content-type", "application/x-www-form-urlencoded")
            .body(body);
        if let Some(cookie) = cookie {
            request = request.header("cookie", session_cookie(cookie));
        }
        if let Some(address) = forwarded_for {
            request = request.header("x-forwarded-for", address);
        }
        Reply::read(request.send().await.expect("the service answers")).await
    }

    /// Sends `secret` to sign-in.
    pub async fn try_sign_in(&self, secret: &str, forwarded_for: Option<&str>) -> Reply {
        self.post_form_from("/sign-in", None, &[("secret", secret)], forwarded_for)
            .await
    }

    /// Signs in with the right secret, returning the session.
    pub async fn sign_in(&self) -> Session {
        self.sign_in_from(None).await
    }

    pub async fn sign_in_from(&self, forwarded_for: Option<&str>) -> Session {
        let reply = self.try_sign_in(&self.secret.clone(), forwarded_for).await;
        assert_eq!(reply.status, 303, "sign-in failed: {}", reply.body);
        let cookie = reply
            .set_cookie()
            .and_then(|header| {
                header
                    .split(';')
                    .next()
                    .and_then(|pair| pair.split_once('='))
                    .map(|(_, value)| value.to_string())
            })
            .expect("sign-in sets the session cookie");
        let page = self.get("/machines", Some(&cookie)).await;
        let csrf = csrf_in(&page.body).expect("a signed-in page carries a CSRF token");
        Session { cookie, csrf }
    }

    /// Adds a machine through the web UI and returns its connect token.
    pub async fn add_machine(&self, session: &Session, name: &str) -> String {
        let reply = self
            .post_form(
                "/machines",
                Some(&session.cookie),
                &[("csrf", &session.csrf), ("name", name)],
            )
            .await;
        assert_eq!(reply.status, 200, "adding {name} failed: {}", reply.body);
        connect_token_in(&reply.body).expect("the page shows the connect token")
    }

    /// `POST /v1/connect` with a connect token.
    pub async fn connect(&self, connect_token: &str) -> Reply {
        let request = self
            .client
            .post(self.url("/v1/connect"))
            .header("authorization", format!("Bearer {connect_token}"));
        Reply::read(request.send().await.expect("the service answers")).await
    }

    /// Adds a machine and connects it, returning its ID and machine token.
    pub async fn connected_machine(&self, session: &Session, name: &str) -> (String, String) {
        let token = self.add_machine(session, name).await;
        let reply = self.connect(&token).await;
        assert_eq!(
            reply.status, 200,
            "connecting {name} failed: {}",
            reply.body
        );
        let json = reply.json();
        (
            json["machine"]["id"].as_str().expect("an ID").to_string(),
            json["token"].as_str().expect("a token").to_string(),
        )
    }

    /// A machine request with a bearer token and optional version.
    pub async fn machine_get(&self, path: &str, token: &str, version: Option<&str>) -> Reply {
        let mut request = self
            .client
            .get(self.url(path))
            .header("authorization", format!("Bearer {token}"));
        if let Some(version) = version {
            request = request.header("orcnotes-version", version);
        }
        Reply::read(request.send().await.expect("the service answers")).await
    }

    /// Opens the live stream.
    pub async fn open_stream(&self, token: &str) -> Stream {
        self.open_stream_after(token, None).await
    }

    /// Opens the live stream asking for operations after `last_event_id`
    /// with `Last-Event-ID`, as a phase 3 machine does; `None` asks for
    /// none, as a 0.4.0 machine does.
    pub async fn open_stream_after(&self, token: &str, last_event_id: Option<i64>) -> Stream {
        let mut request = self
            .client
            .get(self.url("/v1/stream"))
            .header("authorization", format!("Bearer {token}"));
        if let Some(id) = last_event_id {
            request = request.header("last-event-id", id.to_string());
        }
        let response = request.send().await.expect("the service answers");
        Stream {
            status: response.status().as_u16(),
            response,
            buffer: String::new(),
        }
    }

    /// A machine's JSON `POST` with its bearer token.
    pub async fn machine_post(&self, path: &str, token: &str, body: &Value) -> Reply {
        let request = self
            .client
            .post(self.url(path))
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(body.to_string());
        Reply::read(request.send().await.expect("the service answers")).await
    }

    /// `POST /v1/ops` with `ops`, oldest first.
    pub async fn send_ops(&self, token: &str, ops: &[Value]) -> Reply {
        self.machine_post("/v1/ops", token, &serde_json::json!({ "ops": ops }))
            .await
    }

    /// The machine's row in `GET /v1/hello`'s machines, as another machine
    /// sees it.
    pub async fn machine_seen_by(&self, token: &str, id: &str) -> Value {
        let hello = self.machine_get("/v1/hello", token, None).await.json();
        hello["machines"]
            .as_array()
            .expect("machines")
            .iter()
            .find(|machine| machine["id"] == id)
            .cloned()
            .unwrap_or(Value::Null)
    }
}

/// A signed-in browser.
pub struct Session {
    pub cookie: String,
    pub csrf: String,
}

/// A whole answer.
pub struct Reply {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: String,
}

impl Reply {
    async fn read(response: reqwest::Response) -> Reply {
        Reply {
            status: response.status().as_u16(),
            headers: response.headers().clone(),
            body: response.text().await.expect("a body"),
        }
    }

    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body)
            .unwrap_or_else(|error| panic!("not JSON ({error}): {}", self.body))
    }

    pub fn header(&self, name: &str) -> Option<String> {
        self.headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string)
    }

    pub fn set_cookie(&self) -> Option<String> {
        self.header("set-cookie")
    }

    pub fn code(&self) -> String {
        self.json()["error"]["code"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    }
}

/// A live stream being read.
pub struct Stream {
    pub status: u16,
    response: reqwest::Response,
    buffer: String,
}

impl Stream {
    /// Reads until an event named `name` arrives, returning its data, or
    /// `None` when the stream ends or `within` passes first.
    pub async fn next_event(&mut self, name: &str, within: Duration) -> Option<String> {
        let deadline = tokio::time::Instant::now() + within;
        loop {
            if let Some(data) = self.take_event(name) {
                return Some(data);
            }
            let chunk = tokio::time::timeout_at(deadline, self.response.chunk()).await;
            match chunk {
                Ok(Ok(Some(bytes))) => self.buffer.push_str(&String::from_utf8_lossy(&bytes)),
                _ => return None,
            }
        }
    }

    /// Reads until the stream ends, or `within` passes. True when it ended.
    pub async fn ends_within(&mut self, within: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + within;
        loop {
            match tokio::time::timeout_at(deadline, self.response.chunk()).await {
                Ok(Ok(Some(bytes))) => self.buffer.push_str(&String::from_utf8_lossy(&bytes)),
                Ok(Ok(None)) | Ok(Err(_)) => return true,
                Err(_) => return false,
            }
        }
    }

    /// Reads until `count` keep-alive comment lines have arrived, or `within`
    /// passes or the stream ends first. Returns how many arrived.
    pub async fn keep_alives(&mut self, count: usize, within: Duration) -> usize {
        let deadline = tokio::time::Instant::now() + within;
        loop {
            let seen = self
                .buffer
                .lines()
                .filter(|line| line.starts_with(':'))
                .count();
            if seen >= count {
                return seen;
            }
            match tokio::time::timeout_at(deadline, self.response.chunk()).await {
                Ok(Ok(Some(bytes))) => self.buffer.push_str(&String::from_utf8_lossy(&bytes)),
                _ => return seen,
            }
        }
    }

    fn take_event(&mut self, name: &str) -> Option<String> {
        loop {
            let end = self.buffer.find("\n\n")?;
            let block: String = self.buffer[..end].to_string();
            self.buffer.drain(..end + 2);
            let mut event = None;
            let mut data = String::new();
            for line in block.lines() {
                if let Some(value) = line.strip_prefix("event:") {
                    event = Some(value.trim().to_string());
                } else if let Some(value) = line.strip_prefix("data:") {
                    data.push_str(value.trim_start());
                }
            }
            if event.as_deref() == Some(name) {
                return Some(data);
            }
        }
    }
}

/// The CSRF token in a page's forms.
pub fn csrf_in(html: &str) -> Option<String> {
    let start = html.find("name=\"csrf\" value=\"")? + "name=\"csrf\" value=\"".len();
    let end = html[start..].find('"')? + start;
    Some(html[start..end].to_string())
}

/// The connect token a page shows.
pub fn connect_token_in(html: &str) -> Option<String> {
    let start = html.find(secrets::CONNECT_PREFIX)?;
    let token: String = html[start..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    Some(token)
}

/// A secret made at runtime that isn't the service's.
pub fn wrong_secret() -> String {
    secrets::random_hex()
}

fn session_cookie(value: &str) -> String {
    format!("{}={value}", orcnotes_sync_server::web::SESSION_COOKIE)
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("an HTTP client")
}

fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

async fn run(
    data: &TempDir,
    secret: &str,
    clock: &Arc<ShiftedClock>,
    log: &Arc<Mutex<Vec<String>>>,
    setup: Setup,
) -> Running {
    let trust_proxy = setup.trust_proxy;
    let data_dir = data.path().to_string_lossy().to_string();
    let secret = secret.to_string();
    let config = Config::from_env(|name| match name {
        "ORCNOTES_SYNC_ADMIN_SECRET" => Some(secret.clone()),
        "ORCNOTES_SYNC_PUBLIC_URL" => Some(PUBLIC_URL.to_string()),
        "ORCNOTES_SYNC_DATA_DIR" => Some(data_dir.clone()),
        "ORCNOTES_SYNC_BIND" => Some("127.0.0.1".to_string()),
        "ORCNOTES_SYNC_PORT" => None,
        "ORCNOTES_SYNC_TRUST_PROXY" => Some(trust_proxy.to_string()),
        _ => None,
    })
    .expect("valid settings");
    let config = Config { port: 0, ..config };
    let sink = Arc::clone(log);
    let options = Options {
        clock: Arc::clone(clock) as Arc<dyn orcnotes_sync_server::clock::Clock>,
        log: Arc::new(move |line: &str| sink.lock().expect("log lock").push(line.to_string())),
        keep_alive: Duration::from_millis(200),
        header_read_timeout: setup
            .header_read_timeout
            .unwrap_or(orcnotes_sync_server::HEADER_READ_TIMEOUT),
        max_connections: setup
            .max_connections
            .unwrap_or(orcnotes_sync_server::MAX_CONNECTIONS),
        before_stream_registers: setup.before_stream_registers,
    };
    orcnotes_sync_server::start(config, options)
        .await
        .expect("the service starts")
}

/// A `machine.add` operation by the machine `machine`, numbered `machine_seq`,
/// as a machine sends it: an envelope the core writes, as JSON.
pub fn machine_add(machine: &str, machine_seq: i64, name: &str) -> Value {
    use orcnotes_core::sync::operation::{MachineAdd, Operation};
    envelope(
        machine,
        machine_seq,
        None,
        Operation::MachineAdd(body(MachineAdd {
            name: name.to_string(),
            reason: "A build box.".to_string(),
        })),
    )
}

/// A `workspace.create` of the workspace `name`, with the global ID `gid`.
pub fn workspace_create(machine: &str, machine_seq: i64, gid: &str, name: &str) -> Value {
    use orcnotes_core::sync::operation::{InitSource, Operation, WorkspaceCreate};
    envelope(
        machine,
        machine_seq,
        Some(gid.to_string()),
        Operation::WorkspaceCreate(body(WorkspaceCreate {
            name: name.to_string(),
            remote_url: None,
            source: InitSource::Empty,
        })),
    )
}

/// A `workspace.locate` of the workspace with the global ID `gid`, at the
/// folder `path` on the sending machine.
pub fn workspace_locate(machine: &str, machine_seq: i64, gid: &str, path: &str) -> Value {
    use orcnotes_core::sync::operation::{Operation, Ref, WorkspaceLocate};
    envelope(
        machine,
        machine_seq,
        Some(gid.to_string()),
        Operation::WorkspaceLocate(body(WorkspaceLocate {
            workspace: Ref {
                gid: gid.to_string(),
                was: "notes".to_string(),
            },
            path: path.to_string(),
            kind: orcnotes_core::workspace::LocationKind::Folder,
        })),
    )
}

/// A `workspace.rename` of the workspace `gid` from `from` to `to`.
pub fn workspace_rename(machine: &str, machine_seq: i64, gid: &str, from: &str, to: &str) -> Value {
    use orcnotes_core::sync::operation::{Operation, WorkspaceRename};
    envelope(
        machine,
        machine_seq,
        Some(gid.to_string()),
        Operation::WorkspaceRename(body(WorkspaceRename {
            from: from.to_string(),
            to: to.to_string(),
            reason: "A clearer name.".to_string(),
        })),
    )
}

/// A body around `args`, written by `mac` in slot 1.
pub fn body<T>(args: T) -> orcnotes_core::sync::operation::Body<T> {
    use orcnotes_core::sync::operation::{BODY_VERSION, Body, Writer};
    Body {
        scrubbed: None,
        v: BODY_VERSION,
        session: None,
        carry_out: Vec::new(),
        args,
        new: Default::default(),
        writer: Writer {
            name: "mac".to_string(),
            slot: 1,
            known: Vec::new(),
        },
        expect: Default::default(),
        effects: Default::default(),
    }
}

/// The envelope a machine sends around `operation`, as JSON.
pub fn envelope(
    machine: &str,
    machine_seq: i64,
    workspace: Option<String>,
    operation: orcnotes_core::sync::operation::Operation,
) -> Value {
    use orcnotes_core::sync::operation::{ENVELOPE_VERSION, Envelope};
    let envelope = Envelope {
        v: ENVELOPE_VERSION,
        op: format!("op-{machine}-{machine_seq}"),
        machine: machine.to_string(),
        machine_seq,
        workspace,
        schema: orcnotes_core::schema::SCHEMA_VERSION,
        written_by: "0.5.0".to_string(),
        written_at: "2026-12-03T10:00:00.000Z".to_string(),
        base_seq: 0,
        operation,
    };
    serde_json::to_value(envelope).expect("an envelope is JSON")
}
