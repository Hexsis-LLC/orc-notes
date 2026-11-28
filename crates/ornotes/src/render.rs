//! Text renderings shared by several commands.

use ornotes_core::clock;
use ornotes_core::entry::EntrySummary;
use ornotes_core::fog::FogItem;
use ornotes_core::log::LogLine;
use ornotes_core::session::Session;

/// One entry as a list line.
pub fn entry_line(entry: &EntrySummary) -> String {
    let mut line = format!(
        "{}  [{}/{}]  {}  (session {}, changed {})",
        entry.id,
        entry.workflow,
        entry.status,
        entry.title,
        entry.session,
        clock::age(&entry.updated_at)
    );
    if entry.needs_human {
        line.push_str("  needs the human");
    }
    if entry.deleted {
        line.push_str("  deleted");
    }
    line
}

/// One fog item as a list line.
pub fn fog_line(fog: &FogItem) -> String {
    match &fog.entry {
        Some(entry) => format!(
            "{}  {}  (session {}, on {entry})",
            fog.id, fog.title, fog.session
        ),
        None => format!(
            "{}  {}  (session {}, top level)",
            fog.id, fog.title, fog.session
        ),
    }
}

/// One log line: its age, session, text, and the entries it names. Further
/// lines of a multi-line text are indented under it.
pub fn log_line(line: &LogLine) -> String {
    let mut rendered = format!(
        "{}  {}  {}",
        clock::age(&line.written_at),
        line.session,
        line.text.trim_end().replace('\n', "\n    ")
    );
    if !line.entries.is_empty() {
        rendered.push_str(&format!("  ({})", line.entries.join(", ")));
    }
    rendered
}

/// One session as a list line.
pub fn session_line(session: &Session) -> String {
    let state = match session.state {
        ornotes_core::session::SessionState::Open => "open",
        ornotes_core::session::SessionState::Closed => "closed",
        ornotes_core::session::SessionState::Deleted => "deleted",
    };
    format!(
        "{}  ({}, {state})  {} unfinished, {} fog  last activity {}",
        session.name,
        session.harness,
        session.unfinished_count,
        session.fog_count,
        clock::age(&session.last_activity_at)
    )
}

/// A titled block of lines, or nothing when there are none.
pub fn section(title: &str, lines: impl IntoIterator<Item = String>) -> String {
    let lines: Vec<String> = lines.into_iter().map(|line| format!("  {line}")).collect();
    if lines.is_empty() {
        format!("{title}: none")
    } else {
        format!("{title}:\n{}", lines.join("\n"))
    }
}
