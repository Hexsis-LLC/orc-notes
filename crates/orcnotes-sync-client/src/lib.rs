//! The one client the Orc Notes CLI and app share to reach the owner's sync
//! service ([ADR 0016](../../../docs/adr/0016-sync-transport.md)): blocking
//! HTTPS requests on `ureq` over rustls, checked by the platform's
//! certificate verifier, each with a time limit for connecting and for the
//! whole request. It refuses a plain `http://` address except on
//! `localhost` or a loopback address.
//!
//! Nothing here runs until a machine connects: with no `sync.json`
//! connection there is no address to reach.

mod budget;
pub mod connection;
pub mod full_copies;
pub mod in_a_test;
pub mod pages;
pub mod send;
pub mod stream;

pub use budget::Budget;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use ureq::RequestBuilder;
use ureq::typestate::{WithBody, WithoutBody};

/// The header every request carries this machine's clock in, so the
/// service can warn when it's off (sync-service FR-018).
pub const TIME_HEADER: &str = "orcnotes-time";

/// How far the service's clock and this machine's may differ before Orc
/// Notes warns (sync-service FR-018).
pub const SKEW_WARNING_SECONDS: i64 = 60;

/// How many seconds this machine's clock is ahead of the service's, from
/// the service's `time` in an answer, or `None` when it can't be read.
pub fn skew_seconds(service_time: &str) -> Option<i64> {
    orcnotes_core::clock::seconds_since(service_time)
}

/// Time limits for one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timeouts {
    /// For the whole request, the answer's body included.
    pub whole: Duration,
    /// For connecting, TLS included.
    pub connect: Duration,
}

/// The limits for a command a person or agent waits on, such as `sync
/// connect` and `sync status`.
pub const INTERACTIVE: Timeouts = Timeouts {
    whole: Duration::from_secs(10),
    connect: Duration::from_secs(5),
};

/// The most one operation takes in an answer, in bytes: the most the service
/// stores of one, a scrubbed operation or a delete holding only that, with
/// the `seq` and the time the service puts around it.
const LARGEST_OPERATION: usize = orcnotes_core::sync::delete::LONE_DELETE_OVER + 256;

/// The most an answer may hold, in bytes: a [`pages::SMALL_PAGE`] of the
/// largest operations, and what the service says of itself around them.
const ANSWER_BYTES: usize = pages::SMALL_PAGE * LARGEST_OPERATION + 64 * 1024;

/// Why a request didn't get the answer it asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The service couldn't be reached, or didn't answer in time.
    Unreachable(String),
    /// The service answered with an error.
    Refused {
        status: u16,
        code: String,
        message: String,
        /// Whether this answer came from a retry after a 502, so a token
        /// the first attempt carried may already be spent.
        retried: bool,
        /// What the service said beyond its message, such as the
        /// `machine_seq` it expects after a `SEQ_GAP`.
        details: Option<serde_json::Value>,
    },
    /// The service answered with something that isn't what it sends.
    Invalid(String),
    /// The answer was larger than any the service gives to what was asked.
    TooLarge,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Unreachable(why) => write!(f, "couldn't reach the sync service: {why}"),
            Failure::Refused {
                status,
                code,
                message,
                ..
            } => write!(f, "the sync service answered {status} {code}: {message}"),
            Failure::Invalid(why) => {
                write!(f, "the sync service's answer wasn't understood: {why}")
            }
            Failure::TooLarge => write!(
                f,
                "the answer was over {} MiB, larger than any the sync service gives, so something else may be answering at its address, or the service may be newer than Orc Notes here",
                ANSWER_BYTES / (1024 * 1024)
            ),
        }
    }
}

/// The address of a sync service, checked: `https://`, or `http://` only on
/// `localhost` or a loopback address, with no trailing slash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceUrl(String);

impl ServiceUrl {
    /// Checks `text`, or says why it isn't a sync service's address.
    pub fn parse(text: &str) -> Result<ServiceUrl, String> {
        let text = text.trim();
        let (scheme, rest) = text
            .split_once("://")
            .ok_or_else(|| format!("'{text}' isn't an address such as https://sync.example.com"))?;
        let host_part = rest.split(['/', '?', '#']).next().unwrap_or_default();
        if host_part.contains('@') {
            return Err(format!(
                "'{text}' holds a user name or password before its host; give the service's address alone, such as https://sync.example.com, since it's stored and shown in `orcnotes sync status`"
            ));
        }
        let host = host_of(host_part);
        if host.is_empty() {
            return Err(format!("'{text}' names no host"));
        }
        match scheme.to_ascii_lowercase().as_str() {
            "https" => {}
            "http" if is_loopback(host) => {}
            "http" => {
                return Err(format!(
                    "'{text}' is plain HTTP, which would send this machine's token unencrypted; use the service's https:// address (plain http:// is accepted only on localhost)"
                ));
            }
            other => {
                return Err(format!(
                    "'{text}' uses {other}://; a sync service's address starts with https://"
                ));
            }
        }
        if rest.contains(['?', '#']) {
            return Err(format!(
                "'{text}' has a query or fragment; give the service's address only"
            ));
        }
        Ok(ServiceUrl(text.trim_end_matches('/').to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn join(&self, path: &str) -> String {
        format!("{}{path}", self.0)
    }
}

/// The host of `user@host:port`, without brackets around an IPv6 address.
fn host_of(authority: &str) -> &str {
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    if let Some(rest) = authority.strip_prefix('[') {
        return rest.split(']').next().unwrap_or_default();
    }
    authority.split(':').next().unwrap_or_default()
}

fn is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

/// The service as it describes itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceView {
    pub id: String,
    pub version: String,
    /// The service's clock, as stored text.
    pub time: String,
    /// The last operation's `seq` it holds; 0 from a service before phase 3.
    #[serde(default)]
    pub last_seq: i64,
}

/// This machine, as the service knows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThisMachine {
    pub id: String,
    pub name: String,
    pub slot: u8,
    /// The highest `machine_seq` the service holds of this machine, 0 before
    /// its first; `None` from a service before it said, such as 0.4.0, so
    /// nothing is sent again on its account.
    #[serde(default)]
    pub machine_seq: Option<i64>,
}

/// A machine and its status, as the service reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineView {
    pub id: String,
    pub name: String,
    pub slot: u8,
    pub version: Option<String>,
    /// `live`, `seen`, or `never_connected`.
    pub status: String,
    pub last_seen: Option<String>,
    /// Whether it's the machine that asked.
    pub this: bool,
}

/// `GET /v1/hello`'s answer, and the stream's `hello` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub service: ServiceView,
    pub machine: ThisMachine,
    pub machines: Vec<MachineView>,
    /// Whether the service drops the changes a full copy replaces
    /// (`POST /v1/replaced`); an older one doesn't say.
    #[serde(default)]
    pub drops_replaced: bool,
}

/// `POST /v1/replaced`'s answer.
#[derive(Debug, Clone, Deserialize)]
pub struct Dropped {
    /// How many operations it dropped.
    pub dropped: u64,
}

/// `GET /v1/ops`'s answer: the operations, each as JSON, and the service.
#[derive(Debug, Clone, Deserialize)]
pub struct CaughtUp {
    pub ops: Vec<serde_json::Value>,
    pub service: ServiceView,
}

/// `POST /v1/connect`'s answer.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Connected {
    pub service: ServiceView,
    pub machine: ThisMachine,
    /// The machine token, given only here, once.
    pub token: String,
    pub machines: Vec<MachineView>,
}

#[derive(Deserialize)]
struct ErrorBody {
    error: ErrorFields,
}

#[derive(Deserialize)]
struct ErrorFields {
    code: String,
    message: String,
    #[serde(default)]
    details: Option<serde_json::Value>,
}

/// A client for one service.
#[derive(Debug)]
pub struct Client {
    url: ServiceUrl,
    timeouts: Timeouts,
    agent: ureq::Agent,
}

impl Client {
    /// A client for `url` with the given time limits.
    pub fn new(url: &ServiceUrl, timeouts: Timeouts) -> Client {
        Client {
            url: url.clone(),
            timeouts,
            agent: agent(Some(timeouts.whole), timeouts.connect, None),
        }
    }

    pub fn url(&self) -> &ServiceUrl {
        &self.url
    }

    /// This client with other time limits. The two share the connection the
    /// last request left open, so the next one doesn't wait to connect.
    fn within(&self, timeouts: Timeouts) -> Client {
        Client {
            url: self.url.clone(),
            timeouts,
            agent: self.agent.clone(),
        }
    }

    fn get(&self, path: &str) -> RequestBuilder<WithoutBody> {
        self.limit(self.agent.get(self.url.join(path)))
    }

    fn post(&self, path: &str) -> RequestBuilder<WithBody> {
        self.limit(self.agent.post(self.url.join(path)))
    }

    fn limit<Any>(&self, request: RequestBuilder<Any>) -> RequestBuilder<Any> {
        request
            .config()
            .timeout_global(Some(self.timeouts.whole))
            .timeout_connect(Some(self.timeouts.connect))
            .build()
    }

    /// `POST /v1/connect`: swaps a one-time connect token for this
    /// machine's own token.
    pub fn connect(&self, connect_token: &str) -> Result<Connected, Failure> {
        self.send(|client| {
            client
                .post("/v1/connect")
                .header("authorization", format!("Bearer {connect_token}"))
                .header("orcnotes-version", orcnotes_core::VERSION)
                .header(TIME_HEADER, orcnotes_core::clock::system_now())
                .send_empty()
        })
    }

    /// `GET /v1/hello` with this machine's token.
    pub fn hello(&self, machine_token: &str) -> Result<Hello, Failure> {
        self.send(|client| {
            client
                .get("/v1/hello")
                .header("authorization", format!("Bearer {machine_token}"))
                .header("orcnotes-version", orcnotes_core::VERSION)
                .header(TIME_HEADER, orcnotes_core::clock::system_now())
                .call()
        })
    }

    /// `POST /v1/cursor`: the last `seq` this machine applied.
    pub fn report_cursor(&self, machine_token: &str, seq: i64) -> Result<(), Failure> {
        let body = format!("{{\"seq\":{seq}}}");
        self.send::<serde_json::Value>(|client| {
            client
                .post("/v1/cursor")
                .header("authorization", format!("Bearer {machine_token}"))
                .header("orcnotes-version", orcnotes_core::VERSION)
                .header(TIME_HEADER, orcnotes_core::clock::system_now())
                .header("content-type", "application/json")
                .send(body.as_str())
        })
        .map(|_| ())
    }

    /// `POST /v1/replaced`: asks the service to drop the operations of this
    /// machine's that the full copies in `ask` replace.
    pub fn drop_replaced(
        &self,
        machine_token: &str,
        ask: &orcnotes_core::sync::full_copy::Ask,
    ) -> Result<Dropped, Failure> {
        let body = serde_json::to_string(ask).map_err(|why| Failure::Invalid(why.to_string()))?;
        self.send(|client| {
            client
                .post("/v1/replaced")
                .header("authorization", format!("Bearer {machine_token}"))
                .header("orcnotes-version", orcnotes_core::VERSION)
                .header(TIME_HEADER, orcnotes_core::clock::system_now())
                .header("content-type", "application/json")
                .send(body.as_str())
        })
    }

    /// `GET /v1/ops?after=N`: up to 500 operations after the `seq` `after`,
    /// as JSON, each `{seq, received_at, envelope}`.
    pub fn catch_up(&self, machine_token: &str, after: i64) -> Result<CaughtUp, Failure> {
        self.catch_up_at_most(machine_token, after, pages::PAGE)
    }

    /// [`Client::catch_up`], at most `limit` of them.
    pub fn catch_up_at_most(
        &self,
        machine_token: &str,
        after: i64,
        limit: usize,
    ) -> Result<CaughtUp, Failure> {
        Ok(self.ops_after(machine_token, after, limit)?.caught)
    }

    /// [`Client::catch_up_at_most`], saying how large the answer was, or that
    /// it was cut off as too large or too slow.
    fn ops_after(&self, machine_token: &str, after: i64, limit: usize) -> Result<Relayed, Cut> {
        let (caught, arrived) = self.request(|client| {
            client
                .get(&format!("/v1/ops?after={after}&limit={limit}"))
                .header("authorization", format!("Bearer {machine_token}"))
                .header("orcnotes-version", orcnotes_core::VERSION)
                .header(TIME_HEADER, orcnotes_core::clock::system_now())
                .call()
        })?;
        Ok(Relayed { caught, arrived })
    }

    /// Sends a request, and sends it once more at once when a proxy answers
    /// 502: the service closes idle connections sooner than Traefik does, so
    /// a request can rarely land on one it just closed (ADR 0016). The two
    /// share the client's time limit: the second gets only what the first
    /// left, and isn't sent when too little is left (review of PR #208, M1).
    fn send<T: serde::de::DeserializeOwned>(
        &self,
        request: impl Fn(&Client) -> Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<T, Failure> {
        Ok(self.request(request)?.0)
    }

    /// [`Client::send`], with how the answer arrived.
    fn request<T: serde::de::DeserializeOwned>(
        &self,
        request: impl Fn(&Client) -> Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<(T, Arrived), Cut> {
        let started = std::time::Instant::now();
        let response = request(self).map_err(unreachable)?;
        if response.status().as_u16() != 502 {
            return read(response, false);
        }
        let left = self.timeouts.whole.saturating_sub(started.elapsed());
        if left < Budget::SMALLEST {
            return read(response, false);
        }
        let again = Client::new(
            &self.url,
            Timeouts {
                whole: left,
                connect: self.timeouts.connect.min(left),
            },
        );
        read(request(&again).map_err(unreachable)?, true)
    }
}

/// A page of operations as the service gave it, and how it arrived.
struct Relayed {
    caught: CaughtUp,
    arrived: Arrived,
}

/// How large an answer was, and how long it took to arrive and be read once it
/// had begun: without connecting, and without the wait for it to begin.
struct Arrived {
    bytes: usize,
    took: Duration,
}

/// Why an answer wasn't read, saying when asking for less may help.
enum Cut {
    TooLarge,
    /// It began, but wasn't whole in time.
    TooSlow(Failure),
    Failed(Failure),
}

impl From<Failure> for Cut {
    fn from(failure: Failure) -> Cut {
        Cut::Failed(failure)
    }
}

impl From<Cut> for Failure {
    fn from(cut: Cut) -> Failure {
        match cut {
            Cut::TooLarge => Failure::TooLarge,
            Cut::TooSlow(failure) | Cut::Failed(failure) => failure,
        }
    }
}

/// Reads an answer of at most [`ANSWER_BYTES`]: its JSON on success, with
/// how it arrived, or the service's error.
fn read<T: serde::de::DeserializeOwned>(
    response: ureq::http::Response<ureq::Body>,
    retried: bool,
) -> Result<(T, Arrived), Cut> {
    let began = std::time::Instant::now();
    let status = response.status().as_u16();
    let text = response
        .into_body()
        .into_with_config()
        .limit(ANSWER_BYTES as u64)
        .read_to_string()
        .map_err(|error| match error {
            ureq::Error::BodyExceedsLimit(_) => Cut::TooLarge,
            ureq::Error::Timeout(_) => Cut::TooSlow(unreachable(error)),
            error => Cut::Failed(unreachable(error)),
        })?;
    if (200..300).contains(&status) {
        let bytes = text.len();
        return serde_json::from_str(&text)
            .map(|answer| {
                let took = began.elapsed();
                (answer, Arrived { bytes, took })
            })
            .map_err(|error| Failure::Invalid(error.to_string()).into());
    }
    Err(Cut::Failed(
        match serde_json::from_str::<ErrorBody>(&text) {
            Ok(body) => Failure::Refused {
                status,
                code: body.error.code,
                message: body.error.message,
                retried,
                details: body.error.details,
            },
            Err(_) => Failure::Refused {
                status,
                code: format!("HTTP_{status}"),
                message:
                    "the service, or a proxy in front of it, answered without an Orc Notes error"
                        .to_owned(),
                retried,
                details: None,
            },
        },
    ))
}

fn unreachable(error: ureq::Error) -> Failure {
    Failure::Unreachable(match error {
        ureq::Error::Timeout(_) => "it didn't answer in time".to_owned(),
        ureq::Error::HostNotFound => "its host name didn't resolve".to_owned(),
        ureq::Error::ConnectionFailed => "the connection failed".to_owned(),
        other => other.to_string(),
    })
}

/// An agent over rustls with ring and the platform's verifier, which never
/// treats an HTTP status as an error, so the service's own errors can be
/// read, and follows no redirect, so a token is never sent anywhere else.
fn agent(whole: Option<Duration>, connect: Duration, per_read: Option<Duration>) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .http_status_as_error(false)
        .max_redirects(0)
        .user_agent(format!("orcnotes/{}", orcnotes_core::VERSION))
        .timeout_global(whole)
        .timeout_connect(Some(connect))
        .timeout_per_read(per_read)
        .build()
        .new_agent()
}

#[cfg(test)]
mod tests {
    use super::*;

    mod given_an_address {
        use super::*;

        #[test]
        fn when_it_is_https_then_it_is_accepted_without_its_trailing_slash() {
            assert_eq!(
                ServiceUrl::parse("https://sync.example.com/")
                    .unwrap()
                    .as_str(),
                "https://sync.example.com"
            );
        }

        #[test]
        fn when_it_is_plain_http_on_localhost_then_it_is_accepted() {
            assert!(ServiceUrl::parse("http://localhost:8080").is_ok());
        }

        #[test]
        fn when_it_is_plain_http_on_an_ipv4_loopback_address_then_it_is_accepted() {
            assert!(ServiceUrl::parse("http://127.0.0.1:8080").is_ok());
        }

        #[test]
        fn when_it_is_plain_http_on_the_ipv6_loopback_address_then_it_is_accepted() {
            assert!(ServiceUrl::parse("http://[::1]:8080").is_ok());
        }

        #[test]
        fn when_it_is_plain_http_elsewhere_then_it_is_refused() {
            assert!(ServiceUrl::parse("http://sync.example.com").is_err());
        }

        #[test]
        fn when_it_has_no_scheme_then_it_is_refused() {
            assert!(ServiceUrl::parse("sync.example.com").is_err());
        }

        #[test]
        fn when_localhost_is_only_its_user_then_it_is_refused() {
            assert!(ServiceUrl::parse("http://localhost@sync.example.com").is_err());
        }
    }

    /// What an answer's arrival leaves out, which sizes a command's next page
    /// ([`pages`]). A slower machine only makes each of these waits longer, so
    /// none of them depends on its speed.
    mod given_a_page_from_a_service {
        use super::*;
        use std::io::{Read, Write};

        const WAIT: Duration = Duration::from_millis(300);

        /// How long one page took beyond its arrival, from a service that
        /// waits `connecting` on each connection, and `answering` once it
        /// was asked.
        fn beyond_its_arrival(connecting: Duration, answering: Duration) -> Duration {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            std::thread::spawn(move || {
                let mut stream = listener.accept().unwrap().0;
                std::thread::sleep(connecting);
                let _ = stream.read(&mut [0; 16 * 1024]);
                std::thread::sleep(answering);
                let page = r#"{"ops":[],"service":{"id":"s1","version":"0.10.0","time":""}}"#;
                let head = "HTTP/1.1 200 OK\r\ncontent-type: application/json";
                let length = page.len();
                let _ = write!(stream, "{head}\r\ncontent-length: {length}\r\n\r\n{page}");
            });
            let client = Client::new(&ServiceUrl::parse(&url).unwrap(), INTERACTIVE);
            let started = std::time::Instant::now();
            let Ok(answer) = client.ops_after("token", 0, 4) else {
                panic!("the page arrives");
            };
            started.elapsed() - answer.arrived.took
        }

        #[test]
        fn when_the_line_is_slow_to_connect_then_its_arrival_leaves_that_out() {
            let beyond = beyond_its_arrival(WAIT, Duration::ZERO);
            assert!(beyond >= WAIT, "{beyond:?}");
        }

        #[test]
        fn when_the_service_is_slow_to_answer_then_its_arrival_leaves_that_out() {
            let beyond = beyond_its_arrival(Duration::ZERO, WAIT);
            assert!(beyond >= WAIT, "{beyond:?}");
        }
    }

    /// A 0.4.0 service's `hello` names no `machine_seq` (review round 2 of
    /// PR #101), so nothing is sent again on its account.
    #[test]
    fn given_a_hello_without_machine_seq_when_it_is_read_then_its_machine_seq_is_none() {
        let machine: ThisMachine =
            serde_json::from_str(r#"{"id":"m1","name":"mac","slot":1}"#).unwrap();
        assert_eq!(machine.machine_seq, None);
    }
}
