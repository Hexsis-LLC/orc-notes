//! A temporary data folder seeded through the core, for the command tests.
#![allow(dead_code)]

pub mod sync_service;

use orcnotes_core::detect::Locator;
use orcnotes_core::entry::{self, NewEntry};
use orcnotes_core::instruction::{self, Cadence, Layer};
use orcnotes_core::next_step::NextStep;
use orcnotes_core::skill::folders::Variables;
use orcnotes_core::types::{HumanNote, Reason};
use orcnotes_core::workspace::{self, InitSource};
use orcnotes_core::{Store, fog, log, session};
use orcnotes_desktop::commands::{self, FilterArgs, ScopeArgs};
use orcnotes_desktop::state::{AppState, Host, Surroundings};
use orcnotes_desktop::versions::CliVersion;
use serde_json::Value;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// What a development build finds with `home` as its home folder and `claude`
/// in it as Claude Code's, on an account whose own home is elsewhere.
pub fn surroundings(home: &Path) -> Surroundings {
    let home = home.as_os_str().to_owned();
    Surroundings {
        development: true,
        variables: Variables {
            windows: cfg!(windows),
            claude_config_dir: Some(Path::new(&home).join("claude").into_os_string()),
            user_profile: Some(home.clone()),
            home: Some(home.clone()),
            ..Variables::default()
        },
        data_dir: Some(home),
        accounts: vec![PathBuf::from("/the/accounts/own/home")],
    }
}

/// A host that reaches nothing on the person's machine: the coding agents'
/// folders are in `home`, and no CLI is found.
pub fn host(home: &Path) -> Host {
    Host::Fixed {
        around: Box::new(surroundings(home)),
        cli: CliVersion::not_found(),
        revealed: Default::default(),
    }
}

/// The state for the data folder `dir`, with the coding agents' folders in
/// the temporary home returned beside it.
pub fn state(dir: &Path) -> (AppState, TempDir) {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join("claude")).unwrap();
    (AppState::new(dir, host(home.path())), home)
}

/// The next step every seeded unfinished entry carries, as schema 5 needs.
pub const NEXT_STEP: &str = "Ask the owner.";

/// [`NEXT_STEP`], taken by the agent, for tests that add an entry.
pub fn next_step() -> NextStep {
    NextStep::new(NEXT_STEP, "agent").unwrap()
}

/// The note e1 is asked with, then the note it's changed to, each in the
/// shape every new note follows.
pub const FIRST_NOTE: &str = "## What this is\nPick a design.\n\n## What I need from you\nA pick of one design.\n\n## Why it needs you\nThe look is your call.\n\n## Options\n1. A, quiet.\n2. B, soft.\n\n## My recommendation\nA.\n\n## How to answer\nSay A or B in the chat.\n";
pub const SECOND_NOTE: &str = "## What this is\nPick a design, A or B.\n\n## What I need from you\nA pick of one design.\n\n## Why it needs you\nThe look is your call.\n\n## Options\n1. A, quiet.\n2. B, soft.\n\n## My recommendation\nA.\n\n## How to answer\nSay A or B in the chat.\n";

/// A data folder holding workspace `ws` with session `s1`:
/// - e1, a question asked with a human note, changed once (versions 1, 2);
/// - e2, work to do blocked by e1, holding open fog f1;
/// - e3, part of e2;
/// - session fog f2, dismissed as "answered";
/// - a log line naming e1;
/// - a global instruction, `global`.
///
/// Claude Code's folder for the state is `home`, apart from the data folder.
pub struct Seeded {
    pub dir: TempDir,
    pub home: TempDir,
    pub state: AppState,
    pub global: String,
}

pub fn seeded() -> Seeded {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let global = store
        .write(|tx| {
            let ws = workspace::init(
                tx,
                &Locator::Named("ws".to_owned()),
                None,
                &InitSource::Baseline,
            )?;
            let s1 = session::start(tx, &ws, "s1", "claude-code")?;
            let add = |new: NewEntry| entry::add(tx, &ws, &s1, &new);
            add(NewEntry {
                title: "Pick a design".to_owned(),
                workflow: "question".to_owned(),
                status: "asked".to_owned(),
                human_note: Some(HumanNote::new(FIRST_NOTE)?),
                next_step: Some(NextStep::new(NEXT_STEP, "agent")?),
                ..Default::default()
            })?;
            entry::set_human_note(tx, &ws, &s1, "e1", &HumanNote::new(SECOND_NOTE)?)?;
            add(NewEntry {
                title: "Build it".to_owned(),
                workflow: "work".to_owned(),
                status: "todo".to_owned(),
                blocked_by: vec!["e1".to_owned()],
                next_step: Some(NextStep::new(NEXT_STEP, "agent")?),
                ..Default::default()
            })?;
            add(NewEntry {
                title: "Part of it".to_owned(),
                workflow: "work".to_owned(),
                status: "todo".to_owned(),
                parent: Some("e2".to_owned()),
                next_step: Some(NextStep::new(NEXT_STEP, "agent")?),
                ..Default::default()
            })?;
            fog::add(tx, &ws, &s1, "Does it scale?", Some("e2"))?;
            fog::add(tx, &ws, &s1, "Which font?", None)?;
            fog::dismiss(tx, &ws, &s1, "f2", &Reason::new("answered", "reason")?)?;
            log::add(tx, &ws, &s1, "Asked the owner.", &["e1".to_owned()])?;
            Ok(instruction::add(
                tx,
                Layer::Global,
                None,
                None,
                Cadence::Start,
                "Read the plan.",
                None,
            )?
            .id)
        })
        .unwrap();
    let (state, home) = state(dir.path());
    Seeded {
        dir,
        home,
        state,
        global,
    }
}

/// The seeded workspace as an older Orc Notes left it: a database created
/// at schema `version` by the core's own migrations, holding the seeded
/// rows, each table's columns that schema has. A row an older schema's
/// checks refuse is left out.
pub fn at_schema(version: i64) -> Seeded {
    let seeded = seeded();
    let dir = tempfile::tempdir().unwrap();
    let conn = rusqlite::Connection::open(dir.path().join("orcnotes.db")).unwrap();
    // Schema 6's triggers call the write scope's functions.
    orcnotes_core::sync::scope::register(&conn).unwrap();
    orcnotes_core::schema::create_at_version(&conn, version).unwrap();
    conn.execute(
        "ATTACH DATABASE ?1 AS seeded",
        [seeded.dir.path().join("orcnotes.db").to_str().unwrap()],
    )
    .unwrap();
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM main.sqlite_master WHERE type = 'table'")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    conn.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
    for table in tables {
        let columns: Vec<String> = conn
            .prepare(&format!(
                "SELECT name FROM pragma_table_info('{table}', 'main')"
            ))
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let columns = columns
            .iter()
            .map(|c| format!("\"{c}\""))
            .collect::<Vec<_>>()
            .join(", ");
        conn.execute_batch(&format!(
            "INSERT OR IGNORE INTO main.\"{table}\" ({columns}) SELECT {columns} FROM seeded.\"{table}\""
        ))
        .unwrap();
    }
    conn.execute_batch("DETACH DATABASE seeded").unwrap();
    drop(conn);
    let (state, home) = state(dir.path());
    Seeded {
        dir,
        home,
        state,
        global: seeded.global,
    }
}

/// Every read command over the seeded workspace, each with its result or
/// its error's code and message.
pub fn every_read(state: &AppState) -> Vec<(&'static str, Result<Value, String>)> {
    let run = |result: Result<Value, orcnotes_desktop::error::CommandError>| {
        result.map_err(|error| format!("{} {}", error.code, error.message))
    };
    vec![
        ("workspaces", run(commands::workspaces(state))),
        ("waiting_on_you", run(commands::waiting_on_you(state))),
        ("workspace", run(commands::workspace(state, None, "ws"))),
        (
            "entries",
            run(commands::entries(state, None, "ws", &FilterArgs::default())),
        ),
        (
            "map",
            run(commands::map(state, None, "ws", &ScopeArgs::default())),
        ),
        ("entry", run(commands::entry(state, None, "ws", "e2"))),
        (
            "human_note",
            run(commands::human_note(state, None, "ws", "e1", Some(1))),
        ),
        ("history", run(commands::history(state, None, "ws", "e1"))),
        (
            "version",
            run(commands::version(state, None, "ws", "e1", 1)),
        ),
        (
            "compare",
            run(commands::compare(state, None, "ws", "e1", 1, 2)),
        ),
        (
            "activity",
            run(commands::activity(state, None, "ws", None, None)),
        ),
        (
            "session_log",
            run(commands::session_log(state, None, "ws", "s1", None)),
        ),
        (
            "session_overview",
            run(commands::session_overview(state, None, "ws", "s1")),
        ),
        ("harnesses", run(commands::harnesses(state))),
        (
            "machine_instructions",
            run(commands::machine_instructions(state)),
        ),
        (
            "workspace_instructions",
            run(commands::workspace_instructions(state, None, "ws")),
        ),
        (
            "resolve_reference",
            run(commands::resolve_reference(
                state,
                "orcnotes://ws/entry/e1",
                None,
            )),
        ),
    ]
}
