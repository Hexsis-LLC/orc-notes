//! Times the desktop app's read commands against NFR-005's reference
//! workspace (desktop-app spec AC-027): 1,000 entries, 10,000 versions, and 20
//! sessions, one of which holds 200 top-level entries. Each command runs 20
//! times after one warm-up run, and must average under 50 ms. It seeds a
//! temporary data folder through the core, so it never touches real Orc Notes
//! data. `scripts/bench-desktop.sh` runs it with a release build; it exits 1
//! when a command misses the target or fails.
//!
//! With `--seed <dir>`, it only seeds the reference workspace into `dir`,
//! which must be empty or missing, so a person can open it in the app with
//! `ORCNOTES_DATA_DIR=<dir>` and check NFR-005's interaction targets by hand.

use orcnotes_core::detect::Locator;
use orcnotes_core::entry::{self, EntryEdit, NewEntry};
use orcnotes_core::next_step::NextStep;
use orcnotes_core::skill::folders::Variables;
use orcnotes_core::types::HumanNote;
use orcnotes_core::workspace::{self, InitSource};
use orcnotes_core::{Store, fog, log, session};
use orcnotes_desktop::commands::{self, FilterArgs, ScopeArgs};
use orcnotes_desktop::error::CommandResult;
use orcnotes_desktop::state::{AppState, Host, Surroundings};
use orcnotes_desktop::versions::CliVersion;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

const SESSIONS: usize = 20;
const ENTRIES: usize = 1_000;
const VERSIONS_PER_ENTRY: usize = 10;
/// The session holding 200 top-level entries.
const BIG_SESSION_ENTRIES: usize = 200;
const RUNS: u32 = 20;
const TARGET_MS: f64 = 50.0;

const NOTE: &str = "## What this is\nA seeded question.\n\n## What I need from you\nA pick.\n\n## Why it needs you\nOnly a person can pick.\n\n## Options\n1. A.\n2. B.\n\n## My recommendation\nA.\n\n## How to answer\nSay A or B in the chat.\n";

fn session_name(n: usize) -> String {
    format!("s{:02}", n + 1)
}

/// Seeds the reference workspace, `bench`, into `dir`:
/// - s01 holds 200 top-level entries, every third blocked by the one before,
///   so the session's map has chains;
/// - the other 800 entries spread over s02 to s20, in groups of five where
///   the first is the parent of the other four;
/// - every 25th entry is a question waiting on the human, with a note;
/// - every entry has 10 versions: its creation and 9 body edits;
/// - every 10th entry has open fog, and each session has a log line.
fn seed(dir: &Path) {
    let mut store = Store::open(dir).expect("open the store");
    store
        .write(|tx| {
            let ws = workspace::init(
                tx,
                &Locator::Named("bench".to_owned()),
                None,
                &InitSource::Baseline,
            )?;
            let sessions = (0..SESSIONS)
                .map(|n| session::start(tx, &ws, &session_name(n), "claude-code"))
                .collect::<orcnotes_core::Result<Vec<_>>>()?;
            let per_other = (ENTRIES - BIG_SESSION_ENTRIES).div_ceil(SESSIONS - 1);
            for n in 1..=ENTRIES {
                let (s, index) = if n <= BIG_SESSION_ENTRIES {
                    (0, n - 1)
                } else {
                    let k = n - BIG_SESSION_ENTRIES - 1;
                    (1 + k / per_other, k % per_other)
                };
                let session = &sessions[s];
                let asked = n % 25 == 0;
                let parent = (s > 0 && index % 5 != 0).then(|| format!("e{}", n - index % 5));
                let blocked_by = if s == 0 && index > 0 && index % 3 == 0 {
                    vec![format!("e{}", n - 1)]
                } else {
                    Vec::new()
                };
                entry::add(
                    tx,
                    &ws,
                    session,
                    &NewEntry {
                        title: format!("Seeded entry {n}"),
                        workflow: if asked { "question" } else { "work" }.to_owned(),
                        status: if asked { "asked" } else { "todo" }.to_owned(),
                        body: Some(format!("Body of entry {n}.")),
                        parent,
                        blocked_by,
                        human_note: if asked {
                            Some(HumanNote::new(NOTE)?)
                        } else {
                            None
                        },
                        next_step: Some(NextStep::new("Carry on.", "agent")?),
                        ..Default::default()
                    },
                )?;
                let id = format!("e{n}");
                for v in 2..=VERSIONS_PER_ENTRY {
                    entry::edit(
                        tx,
                        &ws,
                        session,
                        &id,
                        &EntryEdit {
                            body: Some(format!("Body of entry {n}, version {v}.")),
                            // A body edit of an entry waiting on the human
                            // rewrites its note too.
                            human_note: if asked {
                                Some(HumanNote::new(NOTE)?)
                            } else {
                                None
                            },
                            ..Default::default()
                        },
                    )?;
                }
                if n % 10 == 0 {
                    fog::add(
                        tx,
                        &ws,
                        session,
                        &format!("Open question on {id}"),
                        Some(&id),
                    )?;
                }
            }
            // Each session's line names that session's first entry, so no entry
            // is named often enough to drift.
            for (n, session) in sessions.iter().enumerate() {
                let first = if n == 0 {
                    1
                } else {
                    BIG_SESSION_ENTRIES + 1 + (n - 1) * per_other
                };
                log::add(
                    tx,
                    &ws,
                    session,
                    "Seeded the session.",
                    &[format!("e{first}")],
                )?;
            }
            Ok(())
        })
        .expect("seed the reference workspace");
}

type Read = Box<dyn Fn(&AppState) -> CommandResult>;

/// Every read command the app's views call, with arguments that reach the
/// reference workspace's largest cases.
fn reads() -> Vec<(&'static str, Read)> {
    let filter = |text: Option<&str>, session: Option<&str>| FilterArgs {
        text: text.map(str::to_owned),
        session: session.map(str::to_owned),
        ..Default::default()
    };
    let scope = |session: Option<&str>, entry: Option<&str>| ScopeArgs {
        session: session.map(str::to_owned),
        entry: entry.map(str::to_owned),
    };
    vec![
        ("database_status", Box::new(commands::database_status)),
        ("workspaces", Box::new(commands::workspaces)),
        ("waiting_on_you", Box::new(commands::waiting_on_you)),
        (
            "workspace",
            Box::new(|s| commands::workspace(s, None, "bench")),
        ),
        (
            "entries (all)",
            Box::new(move |s| commands::entries(s, None, "bench", &filter(None, None))),
        ),
        (
            "entries (text filter)",
            Box::new(move |s| commands::entries(s, None, "bench", &filter(Some("entry 5"), None))),
        ),
        (
            "entries (session s01)",
            Box::new(move |s| commands::entries(s, None, "bench", &filter(None, Some("s01")))),
        ),
        (
            "map (workspace)",
            Box::new(move |s| commands::map(s, None, "bench", &scope(None, None))),
        ),
        (
            "map (session s01)",
            Box::new(move |s| commands::map(s, None, "bench", &scope(Some("s01"), None))),
        ),
        (
            "map (entry e201)",
            Box::new(move |s| commands::map(s, None, "bench", &scope(None, Some("e201")))),
        ),
        (
            "entry",
            Box::new(|s| commands::entry(s, None, "bench", "e201")),
        ),
        (
            "human_note",
            Box::new(|s| commands::human_note(s, None, "bench", "e25", None)),
        ),
        (
            "history",
            Box::new(|s| commands::history(s, None, "bench", "e500")),
        ),
        (
            "version",
            Box::new(|s| commands::version(s, None, "bench", "e500", 5)),
        ),
        (
            "compare",
            Box::new(|s| commands::compare(s, None, "bench", "e500", 1, 10)),
        ),
        (
            "activity",
            Box::new(|s| commands::activity(s, None, "bench", None, None)),
        ),
        (
            "session_log",
            Box::new(|s| commands::session_log(s, None, "bench", "s01", None)),
        ),
        (
            "session_overview",
            Box::new(|s| commands::session_overview(s, None, "bench", "s01")),
        ),
        ("harnesses", Box::new(commands::harnesses)),
        (
            "machine_instructions",
            Box::new(commands::machine_instructions),
        ),
        (
            "workspace_instructions",
            Box::new(|s| commands::workspace_instructions(s, None, "bench")),
        ),
        (
            "resolve_reference",
            Box::new(|s| commands::resolve_reference(s, "orcnotes://bench/entry/e500", None)),
        ),
    ]
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [flag, path] = args.as_slice()
        && flag == "--seed"
    {
        let dir = Path::new(path);
        if dir
            .read_dir()
            .is_ok_and(|mut entries| entries.next().is_some())
        {
            eprintln!("{path} isn't empty; give a new or empty folder.");
            return ExitCode::FAILURE;
        }
        std::fs::create_dir_all(dir).expect("make the data folder");
        seed(dir);
        println!("Seeded the reference workspace, bench, into {path}.");
        return ExitCode::SUCCESS;
    }
    let dir = tempfile::tempdir().expect("make a temporary data folder");
    println!(
        "Seeding {ENTRIES} entries, {} versions, and {SESSIONS} sessions...",
        ENTRIES * VERSIONS_PER_ENTRY
    );
    seed(dir.path());
    // Settings isn't timed, so the host reaches nothing outside the folder.
    let state = AppState::new(
        dir.path(),
        Host::Fixed {
            around: Box::new(Surroundings {
                development: true,
                variables: Variables {
                    windows: cfg!(windows),
                    home: Some(dir.path().into()),
                    user_profile: Some(dir.path().into()),
                    ..Variables::default()
                },
                data_dir: None,
                accounts: Vec::new(),
            }),
            cli: CliVersion::not_found(),
            revealed: Default::default(),
        },
    );

    let mut missed = false;
    for (name, read) in reads() {
        if let Err(error) = read(&state) {
            println!("{name:<24} failed: {} {}", error.code, error.message);
            missed = true;
            continue;
        }
        let start = Instant::now();
        for _ in 0..RUNS {
            let _ = read(&state);
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0 / f64::from(RUNS);
        let verdict = if ms < TARGET_MS { "" } else { "  missed" };
        println!("{name:<24} {ms:>6.1} ms{verdict}");
        missed |= ms >= TARGET_MS;
    }
    if missed {
        eprintln!("A read command missed the {TARGET_MS} ms target or failed.");
        ExitCode::FAILURE
    } else {
        println!("Every read command averages under {TARGET_MS} ms.");
        ExitCode::SUCCESS
    }
}
