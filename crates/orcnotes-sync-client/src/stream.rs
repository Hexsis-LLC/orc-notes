//! The live stream, `GET /v1/stream`: Server-Sent Events read line by line
//! in the WHATWG format, blocking, on the thread that holds it (ADR 0016).
//! A read that waits longer than the silence limit ends the stream, so a
//! connection a proxy dropped without closing is noticed: the service sends
//! a keep-alive every 15 seconds.

use crate::{Failure, ServiceUrl, Timeouts, agent, read, unreachable};
use std::io::{BufRead, BufReader};
use std::time::Duration;

/// How long the stream may stay silent before it counts as dropped.
pub const SILENCE: Duration = Duration::from_secs(40);

/// One event: its type, data, and ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// The `event:` field, or `message` when it has none.
    pub event: String,
    /// The `data:` lines, joined with newlines.
    pub data: String,
    /// The `id:` field, if it had one.
    pub id: Option<String>,
}

/// What the stream sent next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// An event.
    Event(Event),
    /// A keep-alive comment, which only says the stream is still there.
    KeepAlive,
}

/// An open stream.
pub struct EventStream {
    lines: BufReader<ureq::BodyReader<'static>>,
}

/// Opens the live stream with this machine's token. `timeouts.connect`
/// limits connecting, `silence` each wait for more of the stream; the whole
/// stream has no limit. It brings no operations.
pub fn open(
    url: &ServiceUrl,
    machine_token: &str,
    timeouts: Timeouts,
    silence: Duration,
) -> Result<EventStream, Failure> {
    open_after(url, machine_token, timeouts, silence, None)
}

/// [`open`], asking with `Last-Event-ID` for every operation after the
/// `seq` `after`, then each new one, as `op` events (sync-service FR-016).
pub fn open_after(
    url: &ServiceUrl,
    machine_token: &str,
    timeouts: Timeouts,
    silence: Duration,
    after: Option<i64>,
) -> Result<EventStream, Failure> {
    let agent = agent(None, timeouts.connect, Some(silence));
    let request = || {
        let mut request = agent
            .get(url.join("/v1/stream"))
            .header("authorization", format!("Bearer {machine_token}"))
            .header("orcnotes-version", orcnotes_core::VERSION)
            .header(crate::TIME_HEADER, orcnotes_core::clock::system_now())
            .header("accept", "text/event-stream");
        if let Some(after) = after {
            request = request.header("last-event-id", after.to_string());
        }
        request.call()
    };
    let mut response = request().map_err(unreachable)?;
    if response.status().as_u16() == 502 {
        response = request().map_err(unreachable)?;
    }
    if response.status().as_u16() != 200 {
        return Err(read::<serde_json::Value>(response, false)
            .err()
            .map(Failure::from)
            .unwrap_or_else(|| {
                Failure::Invalid("the stream answered without an error".to_owned())
            }));
    }
    Ok(EventStream {
        lines: BufReader::new(response.into_body().into_reader()),
    })
}

impl EventStream {
    /// The next event or keep-alive, `Ok(None)` when the service closed the
    /// stream, or an error when the connection dropped or stayed silent too
    /// long.
    pub fn next_item(&mut self) -> Result<Option<Item>, Failure> {
        let mut event = String::new();
        let mut data: Vec<String> = Vec::new();
        let mut id = None;
        let mut any = false;
        loop {
            let mut line = String::new();
            let read = self
                .lines
                .read_line(&mut line)
                .map_err(|error| Failure::Unreachable(silence_or(error)))?;
            if read == 0 {
                return Ok(None);
            }
            let line = line.trim_end_matches(['\r', '\n']);
            if line.is_empty() {
                if any {
                    return Ok(Some(Item::Event(Event {
                        event: if event.is_empty() {
                            "message".to_owned()
                        } else {
                            event
                        },
                        data: data.join("\n"),
                        id,
                    })));
                }
                continue;
            }
            if line.starts_with(':') {
                if !any {
                    return Ok(Some(Item::KeepAlive));
                }
                continue;
            }
            let (field, value) = match line.split_once(':') {
                Some((field, value)) => (field, value.strip_prefix(' ').unwrap_or(value)),
                None => (line, ""),
            };
            any = true;
            match field {
                "event" => event = value.to_owned(),
                "data" => data.push(value.to_owned()),
                "id" => id = Some(value.to_owned()),
                _ => {}
            }
        }
    }
}

/// Why a read failed: silence, which ureq reports as its own timeout
/// inside the I/O error, or a dropped connection.
fn silence_or(error: std::io::Error) -> String {
    let timed_out = matches!(
        error.kind(),
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
    ) || error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<ureq::Error>())
        .is_some_and(|inner| matches!(inner, ureq::Error::Timeout(_)));
    if timed_out {
        "the stream went silent".to_owned()
    } else {
        format!("the stream dropped: {error}")
    }
}
