//! Reading the operations machines send (sync-service FR-016, ADR 0017):
//! the service parses each envelope with the core's types, refusing what it
//! can't store as written, and never applies a body. It reads a workspace's
//! name from the bodies of the kinds that set it, for the web UI, and, when a
//! machine asks it to drop what a full copy replaces, how a copy sent in
//! parts is numbered, and of what kind, workspace, and machine it is
//! ([`Joining`]).

use axum::http::StatusCode;
use orcnotes_core::sync::operation::{ENVELOPE_VERSION, Envelope, Operation};
use serde_json::Value;

/// The most operations one send may hold.
pub const MAX_OPS_PER_SEND: usize = 100;
/// The largest one operation may be, as JSON.
pub const MAX_OP_BYTES: usize = 256 * 1024;
/// The largest one send may be.
pub const MAX_SEND_BYTES: usize = 2 * 1024 * 1024;
/// The most operations one catch-up returns.
pub const MAX_CATCH_UP: i64 = 500;
/// The oldest schema a machine that sends operations can be at: the one
/// that brought them (schema 6).
pub const OLDEST_SCHEMA: i64 = 6;

/// An operation that passed the checks, ready to store.
#[derive(Debug, Clone)]
pub struct Incoming {
    pub op: String,
    pub machine_seq: i64,
    pub workspace: Option<String>,
    pub kind: String,
    /// The envelope as the machine sent it.
    pub envelope: String,
    /// The workspace's name, from a `workspace.create`, a
    /// `workspace.snapshot`, or a `workspace.rename`'s new name, the one
    /// place the service reads a body (workspace-rename FR-013).
    pub workspace_name: Option<String>,
}

/// The kinds a full copy never replaces, so the service keeps each one a
/// machine sent, however old (prune-old-work FR-002). A workspace's delete is
/// its tombstone, and a machine's share carries no machine that
/// `orcnotes machine add` named, which a later next step may run on: a copy
/// that never met the name stops at it. Every other kind is replaced: a
/// workspace's by the workspace's copy, one naming no workspace by the
/// machine's share.
pub const ALWAYS_KEPT: [&str; 2] = ["workspace.delete", "machine.add"];

/// The kinds that name a workspace and may change something its copy leaves
/// out, which only the machine's share carries: settling friction may add a
/// global, harness, or machine instruction. So a workspace's copy replaces
/// one only together with a machine share sent after it.
pub const NEEDS_SHARE: [&str; 1] = ["friction.settle"];

/// What a machine asks the service to drop: its earlier operations of each
/// workspace a full copy it sent replaces, and, when it names a machine
/// share, those naming no workspace (prune-old-work FR-001).
#[derive(Debug, Clone, serde::Deserialize)]
pub struct Replaced {
    #[serde(default)]
    pub copies: Vec<WorkspaceCopy>,
    #[serde(default)]
    pub machine: Option<CopyRange>,
}

/// One workspace's full copy, by the workspace's global ID and where the
/// copy's operations are.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct WorkspaceCopy {
    pub workspace: String,
    #[serde(flatten)]
    pub range: CopyRange,
}

/// The first and last `machine_seq` of a full copy's operations: the same
/// number for one sent whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
pub struct CopyRange {
    pub first: i64,
    pub last: i64,
}

/// The operation that parts make up, read one part after another in their
/// machine's order. It takes how each part is numbered, and the kind, the
/// workspace, and the machine of the whole, and nothing of the work inside.
#[derive(Debug, Default)]
pub struct Joining {
    of: String,
    parts: i64,
    held: i64,
    text: String,
}

impl Joining {
    /// Takes the next part, by its envelope's JSON: `false` when it isn't
    /// the part that comes next of the same operation.
    pub fn take(&mut self, envelope: &str) -> bool {
        #[derive(serde::Deserialize)]
        struct Part {
            body: Numbered,
        }
        #[derive(serde::Deserialize)]
        struct Numbered {
            of: String,
            part: i64,
            parts: i64,
            text: String,
        }
        let Ok(Part { body }) = serde_json::from_str(envelope) else {
            return false;
        };
        if self.held == 0 {
            self.of = body.of;
            self.parts = body.parts;
        } else if self.of != body.of || self.parts != body.parts {
            return false;
        }
        self.held += 1;
        self.text.push_str(&body.text);
        self.held == body.part
    }

    /// The operation the parts taken make up, once they are all of it.
    pub fn whole(&self) -> Option<Whole> {
        let whole = serde_json::from_str(&self.text).ok()?;
        (self.held == self.parts).then_some(whole)
    }
}

/// What the service reads of an operation that parts make up.
#[derive(Debug, PartialEq, serde::Deserialize)]
pub struct Whole {
    pub kind: String,
    pub workspace: Option<String>,
    pub machine: String,
}

/// Why the service refused an operation, a send, a cursor, or an ask to
/// drop.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
    pub details: Option<Value>,
}

impl Refusal {
    fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Refusal {
        Refusal {
            status,
            code,
            message: message.into(),
            details: None,
        }
    }

    /// A refusal over what the service already holds.
    pub fn conflict(code: &'static str, message: impl Into<String>) -> Refusal {
        Refusal::new(StatusCode::CONFLICT, code, message)
    }

    /// A refusal of what only another machine may do.
    pub fn forbidden(code: &'static str, message: impl Into<String>) -> Refusal {
        Refusal::new(StatusCode::FORBIDDEN, code, message)
    }

    pub fn with_details(mut self, details: Value) -> Refusal {
        self.details = Some(details);
        self
    }

    fn unsupported(message: String) -> Refusal {
        Refusal::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "UNSUPPORTED_OPERATION",
            message,
        )
    }
}

/// Reads one operation of a send by the machine `machine`, refusing one
/// over [`MAX_OP_BYTES`], with an envelope version, schema, kind, or body
/// version this service doesn't know, with a field it doesn't know, or
/// written by another machine.
pub fn read(value: &Value, machine: &str) -> Result<Incoming, Refusal> {
    let text = value.to_string();
    let op = value["op"].as_str().unwrap_or("?").to_string();
    // A `workspace.delete` holding one scrubbed envelope and nothing else
    // may pass the limit by its own envelope: the one inside is no larger
    // than an operation this service already stored (workspace-delete
    // revision 9). Read from the kind and the lists' lengths.
    let lone_delete = is_lone_delete(value);
    // An operation kept scrubbed after a delete, sent again whole after a
    // restore, may pass the limit the same way, from its own machine only:
    // a sent one near the limit gains the marker's bytes (workspace-delete
    // revision 10).
    let resent_scrubbed =
        value["body"]["scrubbed"].is_object() && value["machine"].as_str() == Some(machine);
    let limit = if lone_delete || resent_scrubbed {
        orcnotes_core::sync::delete::LONE_DELETE_OVER
    } else {
        MAX_OP_BYTES
    };
    if text.len() > limit {
        return Err(Refusal::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "OP_TOO_LARGE",
            format!(
                "The operation {op} is {} bytes, over the {limit} an operation may be; nothing in this send was stored.",
                text.len()
            ),
        ));
    }
    if value["v"].as_u64() != Some(u64::from(ENVELOPE_VERSION)) {
        return Err(Refusal::unsupported(format!(
            "The operation {op} has an envelope version this service doesn't read ({}); upgrade the sync service first, then send again.",
            value["v"]
        )));
    }
    let schema = value["schema"].as_i64().unwrap_or_default();
    if !(OLDEST_SCHEMA..=orcnotes_core::schema::SCHEMA_VERSION).contains(&schema) {
        return Err(Refusal::unsupported(format!(
            "The operation {op} was written at schema {schema}, which this service doesn't read; it reads {OLDEST_SCHEMA} to {}. Upgrade the sync service first, then send again.",
            orcnotes_core::schema::SCHEMA_VERSION
        )));
    }
    if value["machine"].as_str() != Some(machine) {
        return Err(Refusal::new(
            StatusCode::FORBIDDEN,
            "OP_MACHINE_MISMATCH",
            format!(
                "The operation {op} names another machine than this token's; a machine sends only its own operations."
            ),
        ));
    }
    let envelope = Envelope::from_json(&text).map_err(|error| {
        let kind = value["kind"].as_str().unwrap_or_default();
        if error.message.contains(&format!("unknown variant `{kind}`")) {
            Refusal::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "UNKNOWN_KIND",
                format!(
                    "The operation {op} is of the kind {kind}, which this service doesn't know; upgrade the sync service first, then send again."
                ),
            )
        } else {
            Refusal::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "INVALID_OPERATION",
                format!("The operation {op} isn't one this service can store: {}", error.message),
            )
        }
    })?;
    let body_version = envelope.operation.common(|common| common.v);
    if body_version == 0 || body_version > envelope.operation.readable_body_version() {
        return Err(Refusal::unsupported(format!(
            "The operation {op}'s body is at version {body_version}, which this service doesn't read; upgrade the sync service first, then send again."
        )));
    }
    let workspace_name = match &envelope.operation {
        Operation::WorkspaceCreate(body) => Some(body.args.name.clone()),
        Operation::WorkspaceSnapshot(body) => Some(body.args.name.clone()),
        Operation::WorkspaceRename(body) => Some(body.args.to.clone()),
        Operation::OperationPart(body) => body.args.workspace_name.clone(),
        _ => None,
    };
    Ok(Incoming {
        kind: envelope.operation.kind(),
        op: envelope.op,
        machine_seq: envelope.machine_seq,
        workspace: envelope.workspace,
        envelope: text,
        workspace_name,
    })
}

/// Whether the envelope `value` is a `workspace.delete` holding one
/// scrubbed form and nothing else: the one shape of delete that may pass
/// the limit (workspace-delete revision 9).
fn is_lone_delete(value: &Value) -> bool {
    value["kind"] == "workspace.delete"
        && value["body"]["scrubbed_operations"]
            .as_array()
            .is_some_and(|scrubbed| scrubbed.len() == 1)
        && value["body"]["erased"].as_array().is_none_or(Vec::is_empty)
        && value["body"]["parted"].as_array().is_none_or(Vec::is_empty)
}

/// [`is_lone_delete`] for an envelope's JSON text.
pub fn lone_delete(envelope: &str) -> bool {
    serde_json::from_str::<Value>(envelope).is_ok_and(|value| is_lone_delete(&value))
}

/// Reads a send's body, `{"ops": [...]}`, refusing one that isn't, or that
/// holds more than [`MAX_OPS_PER_SEND`].
pub fn read_send(body: &[u8], machine: &str) -> Result<Vec<Incoming>, Refusal> {
    let invalid = || {
        Refusal::new(
            StatusCode::BAD_REQUEST,
            "INVALID_REQUEST",
            "Send operations as a JSON object {\"ops\": [...]}, oldest first.",
        )
    };
    let value: Value = serde_json::from_slice(body).map_err(|_| invalid())?;
    let ops = value["ops"].as_array().ok_or_else(invalid)?;
    if ops.len() > MAX_OPS_PER_SEND {
        return Err(Refusal::new(
            StatusCode::BAD_REQUEST,
            "TOO_MANY_OPS",
            format!(
                "A send holds at most {MAX_OPS_PER_SEND} operations; this one holds {}. Send them in parts, oldest first.",
                ops.len()
            ),
        ));
    }
    ops.iter().map(|op| read(op, machine)).collect()
}
