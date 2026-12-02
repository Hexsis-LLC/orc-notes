//! `orcnotes session context --harness <harness> [--pre-compact]`
//! (retro-findings FR-091 to FR-094, FR-098, FR-099): what a harness hook
//! adds to the agent's context. After compaction or a resume, a conversation
//! bound to a session gets that session's summary, and the session is
//! re-armed as `session resume` would; otherwise the agent gets the open
//! sessions to resume. With `--pre-compact`, it prints what the summary must
//! keep and records nothing. It never refuses a hook: anything it can't read
//! is said in its output, which is at most 10,000 characters.

use crate::commands::session::{context_check_line, view_sections};
use crate::context::Context;
use crate::output::{CommandResult, Output};
use crate::render::session_line;
use orcnotes_core::next_step::NextBy;
use orcnotes_core::session::{self, Session};
use orcnotes_core::session_work::{self, SessionView};
use orcnotes_core::types::validate_harness;
use orcnotes_core::workspace::{self, Workspace};
use orcnotes_core::{Result, detect, harness_session};
use serde::Deserialize;
use serde_json::json;
use std::io::Read;
use std::path::PathBuf;

/// The most a hook may add to the context: Claude Code's limit.
pub const LIMIT: usize = 10_000;

/// What a harness hook passes on standard input; anything else is ignored.
#[derive(Debug, Default, Deserialize)]
struct HookInput {
    #[serde(default)]
    session_id: Option<String>,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    cwd: Option<PathBuf>,
}

/// What `session context` found and did.
struct Found {
    session: Option<String>,
    bound: bool,
    rearmed: bool,
    text: String,
}

pub fn run(harness: &str, pre_compact: bool, ctx: &mut Context) -> CommandResult {
    validate_harness(harness)?;
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let hook: HookInput = serde_json::from_str(input.trim()).unwrap_or_default();
    if harness == "claude-code" && !pre_compact {
        export_conversation(hook.session_id.as_deref());
    }
    let found = match find(ctx, &hook, pre_compact) {
        Ok(found) => found,
        Err(error) => Found {
            session: None,
            bound: false,
            rearmed: false,
            text: format!(
                "Orc Notes couldn't read where you stand: {}. Run `orcnotes session resume <name>` for your session before your first write.",
                error.message
            ),
        },
    };
    let text = cap(&found.text, LIMIT);
    Ok(Output::new(
        json!({
            "session": found.session,
            "bound": found.bound,
            "rearmed": found.rearmed,
            "text": text,
        }),
        text,
    ))
}

/// Appends `export ORCNOTES_HARNESS_SESSION=<id>` to the file
/// `CLAUDE_ENV_FILE` names, so the conversation's later Bash commands carry
/// it and `session start` or `resume` can bind it (FR-093). It never fails
/// the hook.
fn export_conversation(id: Option<&str>) {
    let (Some(id), Some(file)) = (
        id.filter(|id| !id.is_empty()),
        std::env::var_os("CLAUDE_ENV_FILE").filter(|file| !file.is_empty()),
    ) else {
        return;
    };
    let quoted = format!("'{}'", id.replace('\'', "'\\''"));
    let line = format!("export {}={quoted}\n", harness_session::ENV);
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .and_then(|mut file| std::io::Write::write_all(&mut file, line.as_bytes()));
}

fn find(ctx: &mut Context, hook: &HookInput, pre_compact: bool) -> Result<Found> {
    let cwd = match &hook.cwd {
        Some(cwd) => cwd.clone(),
        None => ctx.cwd()?,
    };
    let locator = detect::locate(&cwd, None)?;
    let machine = crate::blocks::this_machine();
    let store = ctx.store()?;
    let (workspace, bound) = store.read(|tx| {
        let workspace = workspace::find(tx, &locator)?;
        let bound = match hook.session_id.as_deref() {
            Some(id) => match harness_session::bound(tx, id)? {
                Some(row) => Some(session::get(tx, row)?),
                None => None,
            },
            None => None,
        };
        Ok((workspace, bound))
    })?;
    let bound = bound.filter(|found| {
        found.workspace_id == workspace.id && found.state == session::SessionState::Open
    });
    if pre_compact {
        return pre_compact_text(ctx, &workspace, bound.as_ref());
    }
    let source = hook.source.as_deref().unwrap_or("startup");
    match bound {
        Some(found) if matches!(source, "compact" | "resume") => {
            let view = ctx.store()?.write(|tx| {
                session::reload_context(tx, &workspace, &found, source)?;
                session_work::show(tx, &workspace, &found.name)
            })?;
            Ok(Found {
                session: Some(found.name.clone()),
                bound: true,
                rearmed: true,
                text: summary_text(&view),
            })
        }
        bound => {
            let text = open_sessions_text(ctx, &workspace, machine.as_deref())?;
            Ok(Found {
                session: bound.map(|found| found.name),
                bound: false,
                rearmed: false,
                text,
            })
        }
    }
}

/// The re-armed session's summary, as `session show` prints it, each
/// section cut short with the command that reads the rest, so the whole fits
/// in [`LIMIT`] (FR-091).
fn summary_text(view: &SessionView) -> String {
    let name = &view.summary.session.name;
    let opening = format!(
        "Your context was compacted: Orc Notes made the start instructions pending again; acknowledge them before your next write. You are in the Orc Notes session {name}; every write takes `--session {name}`.\n\nPending start instructions:\n{}",
        view.pending_instructions
            .iter()
            .map(|pending| format!(
                "  {} {}",
                pending.instruction.id,
                pending.instruction.text.trim_end().replace('\n', "\n    ")
            ))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let head = [
        session_line(&view.summary.session),
        context_check_line(view),
    ];
    let sections = view_sections(view);
    for most in [usize::MAX, 20, 10, 5, 2, 0] {
        let body: Vec<String> = sections
            .iter()
            .map(|section| shorten(section, most, name))
            .collect();
        let text = format!("{opening}\n\n{}\n{}", head.join("\n"), body.join("\n"));
        if text.chars().count() <= LIMIT {
            return text;
        }
    }
    opening
}

/// A section with at most `most` of its item lines, ending with the command
/// that reads the rest when any were left out.
fn shorten(section: &str, most: usize, name: &str) -> String {
    let mut lines = section.lines();
    let Some(title) = lines.next() else {
        return String::new();
    };
    let items: Vec<&str> = lines.collect();
    if items.len() <= most {
        return section.to_owned();
    }
    let mut kept: Vec<String> = vec![title.to_owned()];
    kept.extend(items.iter().take(most).map(|line| (*line).to_owned()));
    kept.push(format!(
        "  … {} more lines; run `orcnotes session show {name}` for the rest",
        items.len() - most
    ));
    kept.join("\n")
}

/// The workspace's open sessions on this machine, and the line to resume
/// one (FR-091).
fn open_sessions_text(
    ctx: &mut Context,
    workspace: &Workspace,
    machine: Option<&str>,
) -> Result<String> {
    let sessions: Vec<Session> = ctx.store()?.read(|tx| {
        let this: Option<i64> = match machine {
            Some(gid) => tx
                .query_row("SELECT id FROM machines WHERE gid = ?1", [gid], |row| {
                    row.get(0)
                })
                .ok(),
            None => None,
        };
        let listed = session::list(tx, workspace, false)?;
        let mut mine = Vec::new();
        for found in listed {
            let on: Option<i64> = tx.query_row(
                "SELECT machine_id FROM sessions WHERE id = ?1",
                [found.id],
                |row| row.get(0),
            )?;
            if on.is_none() || on == this {
                mine.push(found);
            }
        }
        Ok(mine)
    })?;
    let mut lines = vec![format!(
        "This is the Orc Notes workspace {}. Run `orcnotes session resume <name>` for your session before your first write.",
        workspace.name
    )];
    if sessions.is_empty() {
        lines.push(
            "No session is open on this machine; start one with `orcnotes session start <name> --harness <harness>`."
                .to_owned(),
        );
    } else {
        lines.push("Open sessions on this machine:".to_owned());
        lines.extend(
            sessions
                .iter()
                .map(|found| format!("  {}", session_line(found))),
        );
    }
    Ok(lines.join("\n"))
}

/// What the summary before compaction must keep (FR-094). It records
/// nothing.
fn pre_compact_text(
    ctx: &mut Context,
    workspace: &Workspace,
    bound: Option<&Session>,
) -> Result<Found> {
    let name = bound.map_or("<name>", |found| found.name.as_str());
    let mut lines = vec![
        "When you summarise this conversation, keep these Orc Notes facts word for word:"
            .to_owned(),
        format!("- The Orc Notes workspace is {}.", workspace.name),
        match bound {
            Some(found) => format!("- The Orc Notes session is {}.", found.name),
            None => "- The name of the Orc Notes session you work in.".to_owned(),
        },
    ];
    if let Some(found) = bound {
        let view = ctx
            .store()?
            .read(|tx| session_work::show(tx, workspace, &found.name))?;
        if let Some(checkpoint) = &view.summary.checkpoint {
            lines.push(format!("- The open checkpoint is {}.", checkpoint.id));
        }
        for entry in &view.summary.unfinished {
            if let (Some(by), Some(step)) = (entry.next_by, &entry.next_step)
                && by != NextBy::Agent
            {
                lines.push(format!(
                    "- {} {}: next step by the {}: {}",
                    entry.id,
                    entry.title,
                    by.as_str(),
                    step
                ));
            }
        }
    }
    lines.push(format!(
        "- After compaction, run `orcnotes session resume {name}` before your next write."
    ));
    Ok(Found {
        session: bound.map(|found| found.name.clone()),
        bound: bound.is_some(),
        rearmed: false,
        text: lines.join("\n"),
    })
}

/// `text` cut to at most `limit` characters at a line break, with a last line
/// saying it was cut.
fn cap(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let note = "\n… cut to fit; run `orcnotes session show <name>` for the rest.";
    let room = limit - note.chars().count();
    let mut kept = String::new();
    for line in text.split_inclusive('\n') {
        if kept.chars().count() + line.chars().count() > room {
            break;
        }
        kept.push_str(line);
    }
    format!("{}{note}", kept.trim_end())
}
