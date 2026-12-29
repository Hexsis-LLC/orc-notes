//! The output contract (ADR 0004): readable text by default, one JSON
//! envelope with `--json`, due instructions, friction the command made
//! pending, the checkpoint it opened, and notices beside the result, and the session the command acted
//! in. In text, notices print on standard
//! output as `notice:` lines before the command's output, never on standard
//! error. A refusal's text ends with one line on standard error that names
//! its code, and says that nothing was changed when that's known.

use orcnotes_core::checkpoint::{
    Checkpoint, CheckpointDue, ItemKind, SettledByWrite, pending_line, ways_text,
};
use orcnotes_core::clock;
use orcnotes_core::data_move::DataMoved;
use orcnotes_core::friction::{self, FrictionDue};
use orcnotes_core::instruction::{Instruction, Layer, once_acknowledged};
use orcnotes_core::place;
use orcnotes_core::renamed::{advised_span, code_span};
use orcnotes_core::{Error, ErrorCode};
use serde_json::{Value, json};
use std::io::{self, Write};
use std::process::ExitCode;

/// A command's successful result.
#[derive(Debug)]
pub struct Output {
    pub data: Value,
    pub text: String,
    pub instructions: Vec<Instruction>,
    /// The friction keys the command made pending: the envelope's
    /// `friction_due` field, and the text's `Friction due:` block.
    pub friction_due: Vec<FrictionDue>,
    /// The checkpoint the command's write opened: the envelope's
    /// `checkpoint` field, and the text's `Checkpoint c<N> due:` block.
    pub checkpoint: Option<CheckpointDue>,
    /// The checkpoint items its write settled by what it did: the envelope's
    /// `settled` field, and the lines right after the write's own text.
    pub settled: Option<SettledByWrite>,
    /// The session the command acted in: the envelope's `session` field, and
    /// the text's last line, `Session: <name>.`.
    pub session: Option<String>,
    /// What became of a write's operation (sync-service FR-017): the
    /// envelope's `sync` field, null for a command that isn't a write, and,
    /// on a connected machine, the text's last line, `Sync: sent.` or
    /// `Sync: queued, …`.
    pub sync: Option<orcnotes_sync_client::send::Report>,
    /// The other machine's read-only copy a read came from (sync-service
    /// FR-028): the envelope's `held_on` field, null for this machine's own
    /// work, and the text's first line.
    pub held_on: Option<(Value, String)>,
    /// Notices the command itself gives, printed after the run's own.
    pub notices: Vec<String>,
}

impl Output {
    pub fn new(data: Value, text: impl Into<String>) -> Output {
        Output {
            data,
            text: text.into(),
            instructions: Vec::new(),
            friction_due: Vec::new(),
            checkpoint: None,
            settled: None,
            session: None,
            sync: None,
            held_on: None,
            notices: Vec::new(),
        }
    }

    pub fn with_instructions(mut self, instructions: Vec<Instruction>) -> Output {
        self.instructions = instructions;
        self
    }

    pub fn with_friction_due(mut self, friction_due: Vec<FrictionDue>) -> Output {
        self.friction_due = friction_due;
        self
    }
}

/// A command's failure, which may still carry due instructions, as a refused
/// session close does.
#[derive(Debug)]
pub struct Failure {
    pub error: Error,
    pub instructions: Vec<Instruction>,
    /// Whether `instructions` are close instructions that no refused close
    /// has stored, so they can't be acknowledged yet: the text then says to
    /// close again first ([`close_first_hint`]) instead of how to
    /// acknowledge them.
    pub unstored_close: bool,
    /// The session the refused command acted in, once it was known. Boxed,
    /// so a failure stays small enough to return by value.
    pub session: Option<Box<str>>,
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Failure {
            error,
            instructions: Vec::new(),
            unstored_close: false,
            session: None,
        }
    }
}

pub type CommandResult = Result<Output, Failure>;

/// What a refused command knows of what it changed (agent-paper-cuts
/// FR-010). What this machine records about the refusal, and what any
/// command does as it starts, isn't a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changed {
    /// It committed nothing.
    Nothing,
    /// It committed something, or can't tell.
    MaybeSomething,
}

/// Prints a result and returns the exit code: 0 on success, 1 on failure.
/// When standard output can't be written, such as a pipe whose reader has
/// gone, it exits 1 and says so on standard error, even when the command
/// already committed (FR-010). `changed` is what a refused command knows of
/// what it changed; a success doesn't read it.
pub fn emit(
    result: CommandResult,
    json: bool,
    notices: &[String],
    data_moved: Option<&DataMoved>,
    changed: Changed,
) -> ExitCode {
    match print_result(result, json, notices, data_moved, changed) {
        Ok(code) => code,
        Err(error) => output_failed(&error),
    }
}

/// [`emit`] for a command refused before it ran, so it changed nothing.
pub fn refuse(
    error: Error,
    json: bool,
    notices: &[String],
    data_moved: Option<&DataMoved>,
) -> ExitCode {
    emit(
        Err(error.into()),
        json,
        notices,
        data_moved,
        Changed::Nothing,
    )
}

fn print_result(
    result: CommandResult,
    json: bool,
    notices: &[String],
    data_moved: Option<&DataMoved>,
    changed: Changed,
) -> io::Result<ExitCode> {
    match result {
        Ok(output) => {
            let mut all = notices.to_vec();
            all.extend(output.notices.iter().cloned());
            let notices = all.as_slice();
            let mut out = String::new();
            if json {
                let envelope = json!({
                    "ok": true,
                    "data": output.data,
                    "instructions": output.instructions,
                    "friction_due": output.friction_due,
                    "checkpoint": output.checkpoint,
                    "settled": output.settled,
                    "notices": notices,
                    "session": output.session,
                    "data_moved": data_moved,
                    "sync": output.sync,
                    "held_on": output.held_on.as_ref().map(|(value, _)| value),
                });
                push_line(&mut out, &envelope.to_string());
            } else {
                push_notices(&mut out, notices);
                if let Some((_, line)) = &output.held_on {
                    push_line(&mut out, line);
                }
                if !output.text.is_empty() {
                    push_line(&mut out, output.text.trim_end());
                }
                if let Some(settled) = &output.settled {
                    push_settled(&mut out, settled);
                }
                push_instructions(
                    &mut out,
                    &output.instructions,
                    &ack_hint(output.session.as_deref()),
                );
                push_friction_due(
                    &mut out,
                    &output.friction_due,
                    output.session.as_deref().unwrap_or("<name>"),
                );
                if let Some(checkpoint) = &output.checkpoint {
                    push_checkpoint_due(
                        &mut out,
                        checkpoint,
                        output.session.as_deref().unwrap_or("<name>"),
                    );
                }
                if let Some(session) = &output.session {
                    if !output.instructions.is_empty()
                        || !output.friction_due.is_empty()
                        || output.checkpoint.is_some()
                    {
                        push_line(&mut out, "");
                    }
                    push_line(&mut out, &session_line(session));
                }
                if let Some(line) = output.sync.as_ref().and_then(|sync| sync.line()) {
                    push_line(&mut out, &line);
                }
            }
            write_stdout(&out)?;
            Ok(ExitCode::SUCCESS)
        }
        Err(failure) => {
            if json {
                let envelope = error_envelope(
                    &failure.error,
                    &failure.instructions,
                    notices,
                    failure.session.as_deref(),
                    data_moved,
                );
                write_stdout(&format!("{envelope}\n"))?;
            } else {
                return Ok(RefusalText::new(&failure, notices, changed).print());
            }
            Ok(ExitCode::from(1))
        }
    }
}

/// A refusal as text, in the order it prints: `notices` and `instructions`
/// on standard output, `error` and `last` on standard error.
struct RefusalText {
    notices: String,
    error: String,
    instructions: String,
    last: String,
}

impl RefusalText {
    fn new(failure: &Failure, notices: &[String], changed: Changed) -> RefusalText {
        let Failure { error, .. } = failure;
        let details = error.details.as_ref();
        let repeated = details.and_then(|details| details.get("repeated"));
        let last = last_line(error.code, changed);
        let mut text = RefusalText {
            notices: String::new(),
            error: String::new(),
            instructions: String::new(),
            last: format!("{last}\n"),
        };
        push_notices(&mut text.notices, notices);
        if repeated == Some(&Value::Bool(true)) && error.code != ErrorCode::ContextCheck {
            // A repeated hold is one line (retro-findings FR-042), but for
            // the context check, whose repeat prints its whole list again.
            // The hold's line says "Refused: " for JSON, and `last` says it
            // here.
            let line = error.message.strip_prefix("Refused: ");
            text.last = format!("{last} {}\n", line.unwrap_or(&error.message));
        } else {
            push_line(&mut text.error, &format!("error: {}", error.message));
            if let Some(details) = details
                && !message_lists_details(error.code)
            {
                for line in detail_lines(details) {
                    push_line(&mut text.error, &format!("  {line}"));
                }
            }
        }
        let session = failure.session.as_deref();
        let hint = if failure.unstored_close {
            close_first_hint(session)
        } else {
            ack_hint(session)
        };
        push_instructions(&mut text.instructions, &failure.instructions, &hint);
        text
    }

    /// Prints it and returns exit code 1. The refusal reaches standard error
    /// even when standard output can't be written; that failure is reported
    /// after it (FR-010), and the last line comes last all the same.
    fn print(&self) -> ExitCode {
        let written = write_stdout(&self.notices);
        write_stderr(&self.error);
        let code = match written.and_then(|()| write_stdout(&self.instructions)) {
            Ok(()) => ExitCode::from(1),
            Err(failure) => output_failed(&failure),
        };
        write_stderr(&self.last);
        code
    }
}

/// The line that ends a refusal's text (agent-paper-cuts FR-010). It says
/// that nothing was changed only when the command knows it.
fn last_line(code: ErrorCode, changed: Changed) -> String {
    match changed {
        Changed::Nothing => format!("REFUSED {code}: nothing was changed."),
        Changed::MaybeSomething => format!("REFUSED {code}."),
    }
}

/// Writes `text` to standard output and flushes it, so a failed write is
/// reported instead of lost.
fn write_stdout(text: &str) -> io::Result<()> {
    if text.is_empty() {
        return Ok(());
    }
    let mut out = stdout_handle()?;
    out.write_all(text.as_bytes())?;
    out.flush()
}

/// Standard output as a file of its own, so a write it refuses because it
/// isn't open for writing (`EBADF`) fails and is reported (FR-010):
/// `io::stdout()` treats `EBADF` as a write that succeeded. A closed
/// standard output can't be detected: before `main`, the Rust runtime
/// reopens a closed descriptor 1 on `/dev/null`, so the command succeeds
/// and its output is lost.
#[cfg(unix)]
fn stdout_handle() -> io::Result<std::fs::File> {
    use std::os::fd::AsFd;
    Ok(std::fs::File::from(
        io::stdout().as_fd().try_clone_to_owned()?,
    ))
}

#[cfg(not(unix))]
fn stdout_handle() -> io::Result<io::StdoutLock<'static>> {
    Ok(io::stdout().lock())
}

/// Writes `text` to standard error. A failure there has nowhere left to be
/// reported, so it is ignored rather than allowed to panic.
pub fn write_stderr(text: &str) {
    let mut err = io::stderr().lock();
    let _ = err.write_all(text.as_bytes());
    let _ = err.flush();
}

/// Reports that standard output couldn't be written and returns exit code 1.
pub fn output_failed(error: &io::Error) -> ExitCode {
    write_stderr(&format!("error: couldn't write the output: {error}\n"));
    ExitCode::from(1)
}

fn push_line(out: &mut String, line: &str) {
    out.push_str(line);
    out.push('\n');
}

/// The JSON error envelope; `session` is the session the refused command
/// acted in, or `None` when it was refused before one was known.
pub fn error_envelope(
    error: &Error,
    instructions: &[Instruction],
    notices: &[String],
    session: Option<&str>,
    data_moved: Option<&DataMoved>,
) -> Value {
    json!({
        "ok": false,
        "error": {
            "code": error.code.as_str(),
            "message": error.message,
            "details": error.details,
        },
        "instructions": instructions,
        "friction_due": [],
        "checkpoint": null,
        "settled": null,
        "notices": notices,
        "session": session,
        "data_moved": data_moved,
    })
}

/// What a write settled by what it did, in the lines `checkpoint settle`
/// prints: each item, then what the writing session's checkpoint has left
/// (agent-paper-cuts FR-061). An item of another session's names it, since
/// its ID is that session's.
fn push_settled(out: &mut String, settled: &SettledByWrite) {
    let own = settled.checkpoint.as_ref().map(|own| own.session.as_str());
    for item in &settled.items {
        let of = if own == Some(item.session.as_str()) {
            String::new()
        } else {
            format!(" of the session {}", item.session)
        };
        push_line(
            out,
            &format!("Settled {}{of} as {}.", item.id, item.outcome),
        );
    }
    if let Some(checkpoint) = &settled.checkpoint {
        push_line(out, &remaining(checkpoint));
    }
}

/// What is still pending in a checkpoint after a settle: one line, the
/// count and the first pending item's line as `CHECKPOINT_PENDING` gives
/// it, pointing at `checkpoint show` for the rest (spec FR-001).
pub fn remaining(checkpoint: &Checkpoint) -> String {
    let pending: Vec<_> = checkpoint.pending().collect();
    let Some(first) = pending.first() else {
        return format!("The checkpoint {} is fully settled.", checkpoint.id);
    };
    let count = match pending.len() {
        1 => "1 pending item".to_owned(),
        n => format!("{n} pending items"),
    };
    format!(
        "{} has {count}; next: {}. All of them: {}.",
        checkpoint.id,
        pending_line(first, &checkpoint.session),
        advised_span(
            "orcnotes checkpoint show --session {}",
            &[&checkpoint.session]
        )
    )
}

/// The line that ends the text of a command that acted in a session.
pub fn session_line(session: &str) -> String {
    format!("Session: {session}.")
}

/// Prints a usage error and returns exit code 2.
pub fn usage_error(message: &str, json: bool) -> ExitCode {
    if json {
        let error = Error::new(ErrorCode::Usage, message.trim().to_owned());
        if let Err(failure) = write_stdout(&format!(
            "{}\n",
            error_envelope(&error, &[], &[], None, None)
        )) {
            return output_failed(&failure);
        }
    } else {
        let last = last_line(ErrorCode::Usage, Changed::Nothing);
        write_stderr(&format!("{}\n{last}\n", message.trim_end()));
    }
    ExitCode::from(2)
}

fn push_notices(out: &mut String, notices: &[String]) {
    for notice in notices {
        push_line(out, &format!("notice: {notice}"));
    }
}

/// Prints due instructions, each of which the session acknowledges before it
/// writes again or closes, and `hint`, what to do with them (ADR 0006).
fn push_instructions(out: &mut String, instructions: &[Instruction], hint: &str) {
    if instructions.is_empty() {
        return;
    }
    push_line(out, "\nInstructions due:");
    for instruction in instructions {
        push_line(out, &instruction_line(instruction));
    }
    push_line(out, hint);
}

/// Prints the friction keys a command made pending, each of which holds the
/// session's writes until it is settled with the command its policy allows
/// (spec FR-023, ADR 0004).
fn push_friction_due(out: &mut String, due: &[FrictionDue], session: &str) {
    if due.is_empty() {
        return;
    }
    push_line(out, "\nFriction due:");
    for key in due {
        push_line(out, &friction_due_line(key));
        for note in &key.notes {
            push_line(out, &format!("    note: {note}"));
        }
        push_line(
            out,
            &format!(
                "    Settle it with {}, or dismiss it with {}.",
                code_span(&key.settle),
                code_span(&friction::dismiss_command(&key.key, session))
            ),
        );
    }
}

/// Prints the checkpoint a command's write opened, which holds the
/// session's writes until each item is settled, with every way to settle
/// each, the action first (spec FR-032, ADR 0004).
fn push_checkpoint_due(out: &mut String, checkpoint: &CheckpointDue, session: &str) {
    push_line(out, &format!("\nCheckpoint {} due:", checkpoint.id));
    for item in &checkpoint.items {
        push_line(
            out,
            &checkpoint_item_line(&item.id, item.kind, item.subject.as_deref(), &item.text),
        );
        let ways = ways_text(item.kind, &item.settle, &item.alternatives, session);
        push_line(out, &format!("    To settle it, {ways}."));
    }
    push_line(
        out,
        &format!(
            "Each item holds the session's writes until it is settled. {}.",
            orcnotes_core::checkpoint::GOES_THROUGH
        ),
    );
}

/// One checkpoint item as a text line: `- <id> [<kind>] <subject> <text>`.
pub fn checkpoint_item_line(id: &str, kind: ItemKind, subject: Option<&str>, text: &str) -> String {
    let subject = subject
        .map(|subject| format!("{subject} "))
        .unwrap_or_default();
    let text = text.lines().next().unwrap_or_default();
    format!("- {id} [{kind}] {subject}{text}")
}

/// One pending friction key as a text line: `- <key> [<kind>] <count> of
/// <threshold> occurrences; policy <mode>, from <source>`.
pub fn friction_due_line(due: &FrictionDue) -> String {
    format!(
        "- {} [{}] {} of {} occurrences; policy {}, from {}",
        due.key,
        due.kind,
        due.count,
        due.threshold,
        due.policy.mode,
        due.policy.source.label(due.kind)
    )
}

/// What a list with nothing in it says: `how` to write the first one, but
/// not in a read of another machine's `copy`, which no command here writes
/// to.
pub fn none_yet(nothing: &str, how: &str, copy: bool) -> String {
    if copy {
        format!("{nothing}.")
    } else {
        format!("{nothing}; {how}.")
    }
}

/// How to acknowledge each due or pending instruction in `session`.
pub fn ack_hint(session: Option<&str>) -> String {
    format!(
        "Do what each says, then acknowledge it with {} (add --note <text> to say what you did).",
        match session {
            Some(session) =>
                advised_span("orcnotes instructions ack <id> --session {}", &[&session]),
            None => advised_span("orcnotes instructions ack <id> --session <name>", &[]),
        }
    )
}

/// What to do with close instructions in `session` that no refused close
/// has stored: a close instruction can be acknowledged only once a close is
/// refused over it (spec FR-016, FR-017).
fn close_first_hint(session: Option<&str>) -> String {
    format!(
        "Do what each says. A close instruction can be acknowledged only once {} is refused over it, so settle the refusal above, then close again.",
        match session {
            Some(session) => advised_span("orcnotes session close {}", &[&session]),
            None => advised_span("orcnotes session close <name>", &[]),
        }
    )
}

/// One instruction as a text line: `- [<layer>, <cadence>] <text> (<id>)`.
pub fn instruction_line(instruction: &Instruction) -> String {
    format!(
        "- [{}, {}] {} ({})",
        instruction.layer_label(),
        instruction.cadence,
        instruction.text,
        instruction.id
    )
}

/// What a listed instruction's line ends with when another that applies here
/// says exactly the same: which, and the command that removes one, with the
/// machine it runs on when that isn't this one (agent-paper-cuts FR-032).
/// `read_from` is the machine whose copy the list comes from, if any, whose
/// own instructions change only there.
pub fn copy_mark(instruction: &Instruction, read_from: Option<&str>) -> String {
    let Some(Some(same)) = &instruction.same_as else {
        return String::new();
    };
    let spare = &same.spare;
    let owner = spare.owner.as_ref().map(|owner| owner.name.as_str());
    let there = owner.or(read_from).map(|name| format!(" on {name}"));
    let remove = || match spare.layer {
        Layer::Workspace => advised_span(
            "orcnotes instructions remove {} --reason <text> --session <name>",
            &[&spare.id],
        ),
        _ => advised_span(
            "orcnotes instructions remove {} --reason <text>",
            &[&spare.id],
        ),
    };
    let remove = if there.is_some() {
        place::elsewhere(remove)
    } else {
        remove()
    };
    let from = same
        .owner
        .as_ref()
        .map(|owner| format!(" from {}", owner.name));
    let once = if spare.pending {
        format!("{}, ", once_acknowledged(&spare.id))
    } else {
        String::new()
    };
    format!(
        "  same as {}{}; {once}remove one with {remove}{}",
        same.id,
        from.unwrap_or_default(),
        there.unwrap_or_default()
    )
}

/// Whether a refusal's message already lists, one by one, what its details
/// hold, so the text leaves the detail lines out rather than print each item
/// twice: `CHECKPOINT_PENDING` gives a line per pending item and
/// `FRICTION_PENDING` each pending key with its settle command, and
/// `ENTRIES_NOT_DELETABLE` why each entry can't go, and
/// `ENTRY_REMOVED` the entry and its date, and
/// `FINISHED_ENTRIES_PENDING` the commands that clear it, and
/// `INSTRUCTION_EXISTS` the instruction and its machine, and
/// `FRICTION_KEY_EXISTS` each key the new one repeats, and
/// `STALE_SESSIONS` a line per session, and `HUMAN_NOTE_INVALID` each
/// problem of each note. `--json` keeps the details whole.
fn message_lists_details(code: ErrorCode) -> bool {
    matches!(
        code,
        ErrorCode::CheckpointPending
            | ErrorCode::FrictionPending
            | ErrorCode::ContextCheck
            | ErrorCode::EntryNotFound
            | ErrorCode::EntriesNotDeletable
            | ErrorCode::EntryRemoved
            | ErrorCode::FinishedEntriesPending
            | ErrorCode::HumanNoteInvalid
            | ErrorCode::InstructionExists
            | ErrorCode::FrictionKeyExists
            | ErrorCode::StaleSessions
    )
}

fn detail_lines(details: &Value) -> Vec<String> {
    let Some(object) = details.as_object() else {
        return vec![details.to_string()];
    };
    let mut lines = Vec::new();
    for (key, value) in object {
        match value {
            // Only `--json` says a hold isn't a repeat (agent-paper-cuts
            // FR-011).
            Value::Bool(false) if key == "repeated" => {}
            Value::Array(items) if items.iter().all(Value::is_object) => {
                for item in items {
                    lines.push(format!("{key}: {}", detail_item(item)));
                }
            }
            Value::Array(items) => {
                let joined: Vec<String> = items
                    .iter()
                    .map(|item| {
                        item.as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| item.to_string())
                    })
                    .collect();
                lines.push(format!("{key}: {}", joined.join(", ")));
            }
            Value::String(text) => lines.push(format!("{key}: {text}")),
            other => lines.push(format!("{key}: {other}")),
        }
    }
    lines
}

/// One listed item of a refusal's details as text: its ID or name, then its
/// title or text, then how long it has been idle or overdue, or when it was
/// written, or the item as JSON when it has none of these.
fn detail_item(item: &Value) -> String {
    let text = |key: &str| item.get(key).and_then(Value::as_str);
    let mut parts: Vec<String> = [
        text("id").or_else(|| text("name")).or_else(|| text("key")),
        text("title").or_else(|| text("text")),
    ]
    .into_iter()
    .flatten()
    .map(str::to_owned)
    .collect();
    if let Some(secs) = item.get("idle_for").and_then(Value::as_i64) {
        parts.push(format!("(idle {})", clock::span(secs)));
    }
    if let Some(secs) = item.get("overdue_by").and_then(Value::as_i64) {
        parts.push(format!("(overdue by {})", clock::span(secs)));
    }
    if let Some(at) = text("written_at") {
        parts.push(format!("(written {})", clock::age(at)));
    }
    if parts.is_empty() {
        return item.to_string();
    }
    parts.join(" ")
}

/// Serializes a value for `data`.
pub fn to_value(value: impl serde::Serialize) -> Value {
    serde_json::to_value(value).expect("command data always serializes")
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every error code, so one added later ends its refusal the same way
    // (agent-paper-cuts AC-010).
    mod given_a_refusal_of_each_error_code_with_a_notice_details_and_an_instruction_due {
        use super::*;

        fn setup(code: ErrorCode, changed: Changed) -> String {
            let error = Error::new(code, "a message").with_details(json!({"entry": "e1"}));
            let failure = Failure {
                instructions: vec![instruction()],
                ..Failure::from(error)
            };
            joined(&RefusalText::new(
                &failure,
                &["a notice".to_owned()],
                changed,
            ))
        }

        #[test]
        fn then_the_last_line_says_nothing_was_changed_when_its_known() {
            let wrong: Vec<String> = ErrorCode::ALL
                .iter()
                .map(|code| (code, setup(*code, Changed::Nothing)))
                .filter(|(code, text)| {
                    !text.ends_with(&format!("\nREFUSED {code}: nothing was changed.\n"))
                })
                .map(|(_, text)| text)
                .collect();
            assert!(wrong.is_empty(), "{wrong:#?}");
        }

        #[test]
        fn then_the_last_line_is_only_the_code_when_it_isnt_known() {
            let wrong: Vec<String> = ErrorCode::ALL
                .iter()
                .map(|code| (code, setup(*code, Changed::MaybeSomething)))
                .filter(|(code, text)| !text.ends_with(&format!("\nREFUSED {code}.\n")))
                .map(|(_, text)| text)
                .collect();
            assert!(wrong.is_empty(), "{wrong:#?}");
        }
    }

    /// The refusal's text with both streams joined, in the order it prints.
    fn joined(text: &RefusalText) -> String {
        [&text.notices, &text.error, &text.instructions, &text.last]
            .map(String::as_str)
            .concat()
    }

    fn instruction() -> Instruction {
        use orcnotes_core::instruction::{Cadence, Layer, Scope};
        Instruction {
            row_id: 1,
            workspace_id: None,
            id: "i1".to_owned(),
            layer: Layer::Global,
            harness: None,
            cadence: Cadence::Close,
            text: "Do it.".to_owned(),
            scope: Scope {
                layer: Layer::Global,
                harness: None,
                machine: None,
            },
            owner: None,
            owned_here: true,
            everywhere: false,
            not_applied: None,
            same_as: None,
            removal: None,
        }
    }
}
