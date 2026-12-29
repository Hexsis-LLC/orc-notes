//! Shared helpers for the CLI's integration tests: each test runs the built
//! binary against its own temporary home, data folder, Claude Code folder,
//! PATH, and repository.
#![allow(dead_code)]

pub mod advice;
pub mod checkpoint;
pub mod full_copy;
pub mod linked;
pub mod machines;
pub mod old_log;
pub mod source;
pub mod sync_service;
#[cfg(unix)]
pub mod terminal;

use assert_cmd::Command;
use orcnotes_core::version::FIELDS;
use serde_json::Value;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// The result of one CLI run.
#[derive(Debug)]
pub struct Run {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Run {
    /// Standard output parsed as the one JSON object it must be.
    pub fn json(&self) -> Value {
        serde_json::from_str(self.stdout.trim()).unwrap_or_else(|error| {
            panic!("stdout isn't one JSON object ({error}): {}", self.stdout)
        })
    }
}

/// A temporary environment: data folder, Claude Code folder, a `bin` folder
/// that is the whole PATH, and a repository (a folder with a `.git`
/// directory). The `bin` folder's `orcnotes` links to the built binary, so
/// every run is the installed CLI unless a test sets PATH itself. The home is
/// a temporary folder too, which holds Claude Code's, and every other folder a
/// harness uses, so every run also passes the check on a build that isn't the
/// installed CLI.
pub struct Env {
    pub root: TempDir,
    pub data: PathBuf,
    pub claude: PathBuf,
    pub bin: PathBuf,
    pub repo: PathBuf,
    /// Whether runs give the next step a command needs when it leaves it
    /// out; see [`Env::args_with_next_step`]. On by default, so tests of other
    /// rules don't each repeat it; the tests of next steps turn it off.
    pub fill_next_steps: bool,
    /// Whether a `session start` that succeeds has its first checkpoint
    /// opened and settled at once; see [`Env::settle_first_checkpoint`]. On
    /// by default, so the session's writes in a test, which runs well within
    /// the checkpoint's minimum interval, never bring one due; the tests of
    /// checkpoints turn it off.
    pub settle_first_checkpoints: bool,
    /// The environment's `sync-live.lock`, held as a live app holds it, so
    /// the CLI takes no catch-up before a command and the tests of
    /// several machines say when each catches up, with `sync now`
    /// (sync-service FR-021). The tests of that catch-up release it with
    /// [`Env::close_app`].
    live: std::sync::Mutex<Option<std::fs::File>>,
    app_live: std::sync::atomic::AtomicBool,
}

impl Env {
    /// Releases the environment's `sync-live.lock`, as when no app is live,
    /// so each command catches up first (sync-service FR-021).
    pub fn close_app(&self) {
        self.app_live
            .store(false, std::sync::atomic::Ordering::SeqCst);
        self.live.lock().unwrap().take();
    }

    /// Holds `sync-live.lock` while the app counts as live, once the data
    /// folder exists: the catch-up only runs on a connected machine, whose
    /// data folder does.
    fn hold_live_lock(&self) {
        if !self.app_live.load(std::sync::atomic::Ordering::SeqCst) || !self.data.is_dir() {
            return;
        }
        let mut live = self.live.lock().unwrap();
        if live.is_none() {
            let file = std::fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(self.data.join("sync-live.lock"))
                .unwrap();
            file.try_lock().unwrap();
            *live = Some(file);
        }
    }

    /// Runs `args` in this test process, in the environment's checkout and
    /// data folder, recorded as the binary records a write: for arguments
    /// too large for one process argument on Linux (128 KiB). It sends
    /// nothing; the next write through the CLI sends what it recorded.
    pub fn in_process(&self, args: &[&str]) {
        use clap::Parser;
        use orcnotes_core::sync::settings::{Files, writer};
        let mut all = vec!["orcnotes"];
        all.extend_from_slice(args);
        let mut cli = orcnotes::cli::Cli::parse_from(all);
        let mut store = orcnotes_core::Store::open(&self.data).unwrap();
        store.set_writer(writer(&Files::in_dir(&self.data)).unwrap());
        let mut ctx = orcnotes::context::Context::new(&cli, String::new())
            .with_store(store)
            .with_cwd(self.repo.clone());
        let prepared = orcnotes::operations::prepare(&mut cli.command).unwrap();
        ctx.record_as(cli.command.clone(), prepared);
        if let Err(failure) = orcnotes::commands::run(&cli.command, &mut ctx) {
            panic!(
                "in process: {} ({:?})",
                failure.error.message, failure.error.code
            );
        }
    }

    /// A new environment with the skill installed and acknowledged, so writes
    /// pass the skill gate.
    pub fn new() -> Env {
        let env = Env::without_skill();
        env.ok(&["skills", "install", "--all"]);
        env.ok(&["skills", "ack"]);
        env
    }

    /// A new environment with no copy of the skill installed, for the tests
    /// of the skill itself.
    pub fn without_skill() -> Env {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        let claude = root.path().join("home").join("claude");
        let bin = root.path().join("bin");
        let repo = root.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(&claude).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        link_file(&built_binary(), &bin.join(binary_name()));
        Env {
            root,
            data,
            claude,
            bin,
            repo,
            fill_next_steps: true,
            settle_first_checkpoints: true,
            live: std::sync::Mutex::new(None),
            app_live: std::sync::atomic::AtomicBool::new(true),
        }
    }

    /// A new environment whose repository is initialised from the baseline
    /// and has the session `s1` in `claude-code`, whose start instructions
    /// are acknowledged so it can write.
    pub fn with_session() -> Env {
        let env = Env::new();
        env.ok(&["init"]);
        env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        env.ack_pending("s1");
        env
    }

    /// Acknowledges every instruction pending in `session`, such as the start
    /// instructions of a session a test started or the `every:<N>` ones a
    /// long test brings due, so its writes go on.
    pub fn ack_pending(&self, session: &str) {
        let listed = self.json(&["--session", session, "instructions", "pending"]);
        for pending in listed["data"]["pending_instructions"].as_array().unwrap() {
            let id = pending["id"].as_str().unwrap();
            self.ok(&["--session", session, "instructions", "ack", id]);
        }
    }

    pub fn command(&self, dir: &Path) -> Command {
        self.hold_live_lock();
        let mut command = self.command_with_home(dir);
        command.env("ORCNOTES_DATA_DIR", &self.data);
        command
    }

    /// A command with `HOME`, `USERPROFILE`, which is the home folder on
    /// Windows, and `XDG_DATA_HOME` inside the temporary root and no `ORCNOTES_DATA_DIR`, so the CLI resolves its data folder the
    /// way an installed one does, under [`Env::home`] (rename track NFR-001).
    pub fn command_with_home(&self, dir: &Path) -> Command {
        let mut command = Command::cargo_bin("orcnotes").unwrap();
        command
            .current_dir(dir)
            .env("HOME", self.home())
            .env("USERPROFILE", self.home())
            .env("XDG_DATA_HOME", self.app_data())
            .env("CLAUDE_CONFIG_DIR", &self.claude)
            .env("PATH", &self.bin)
            .env_remove("ORCNOTES_DATA_DIR");
        for name in inherited_variables() {
            command.env_remove(name);
        }
        command
    }

    /// The temporary home every run gets.
    pub fn home(&self) -> PathBuf {
        self.root.path().join("home")
    }

    /// The OS app-data folder under [`Env::home`], where an installed CLI
    /// keeps its data folder.
    pub fn app_data(&self) -> PathBuf {
        if cfg!(target_os = "macos") {
            self.home().join("Library/Application Support")
        } else {
            self.home().join(".local/share")
        }
    }

    /// Acknowledges every close instruction that applies to `session`, so
    /// its next close succeeds. A close instruction is pending only once a
    /// close is refused over it, so when any applies this runs `session
    /// close`, which `session`, empty by then, must refuse over them, then
    /// acknowledges each.
    pub fn ack_close(&self, session: &str) {
        let view = self.json(&["--session", session, "instructions"]);
        let any_close = ["global", "harness", "workspace"].iter().any(|layer| {
            view["data"][layer]
                .as_array()
                .unwrap()
                .iter()
                .any(|instruction| instruction["cadence"] == "close")
        });
        if !any_close {
            return;
        }
        let refused = self.json(&["session", "close", session]);
        assert_eq!(
            refused["error"]["code"], "INSTRUCTIONS_PENDING",
            "the close of {session} wasn't refused over its close instructions: {refused}"
        );
        self.ack_pending(session);
    }

    /// `args` with `--next-step` and `--next-by` added when
    /// [`Env::fill_next_steps`] is on, they aren't given, and the command
    /// needs them: `entry add` and `fog promote` always, and `entry status`,
    /// `entry workflow`, and `entry restore` when the entry lands in an
    /// unfinished status, read from the database.
    pub fn args_with_next_step<'a>(&self, args: &[&'a str]) -> Vec<&'a str> {
        let mut all = args.to_vec();
        if !self.fill_next_steps
            || args
                .iter()
                .any(|arg| *arg == "--next-step" || *arg == "--next-by")
        {
            return all;
        }
        let Some(at) = args.windows(2).position(|pair| {
            matches!(
                pair,
                ["entry", "add" | "status" | "workflow" | "restore"] | ["fog", "promote"]
            )
        }) else {
            return all;
        };
        let rest = &args[at + 1..];
        let positional = |index: usize| {
            rest.iter()
                .skip(1)
                .filter(|arg| !arg.starts_with("--"))
                .nth(index)
                .copied()
        };
        let flag = |name: &str| {
            rest.iter()
                .position(|arg| *arg == name)
                .and_then(|index| rest.get(index + 1))
                .copied()
        };
        let unfinished = match rest[0] {
            "add" | "promote" => true,
            "status" => match (positional(0), positional(1)) {
                (Some(entry), Some(status)) => self.lands_unfinished(
                    "SELECT st.status_group FROM entries e
                       JOIN statuses st ON st.workflow_id = e.workflow_id
                      WHERE 'e' || e.number = ?1 AND st.name = ?2",
                    &[entry, status],
                ),
                _ => false,
            },
            "workflow" => match (positional(1), flag("--status")) {
                (Some(workflow), Some(status)) => self.lands_unfinished(
                    "SELECT st.status_group FROM workflows w
                       JOIN statuses st ON st.workflow_id = w.id
                      WHERE w.name = ?1 AND st.name = ?2",
                    &[workflow, status],
                ),
                _ => false,
            },
            "restore" => match positional(0) {
                Some(entry) => self.lands_unfinished(
                    "SELECT st.status_group FROM entries e
                       JOIN statuses st ON st.id = e.status_id
                      WHERE 'e' || e.number = ?1",
                    &[entry],
                ),
                None => false,
            },
            _ => false,
        };
        if unfinished {
            all.extend(["--next-step", NEXT_STEP, "--next-by", "agent"]);
        }
        all
    }

    /// Whether any status group `sql` selects for `params` is unfinished.
    /// False before the database exists.
    fn lands_unfinished(&self, sql: &str, params: &[&str]) -> bool {
        let path = self.data.join("orcnotes.db");
        if !path.exists() {
            return false;
        }
        let conn = rusqlite::Connection::open(path).unwrap();
        let mut stmt = conn.prepare(sql).unwrap();
        let groups: Vec<String> = stmt
            .query_map(rusqlite::params_from_iter(params), |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        groups.iter().any(|group| group != "done")
    }

    /// Runs the CLI in `dir` with extra environment variables.
    pub fn run_with(&self, dir: &Path, args: &[&str], envs: &[(&str, &str)]) -> Run {
        let args = self.args_with_next_step(args);
        let mut command = self.command(dir);
        command.args(&args);
        for (key, value) in envs {
            command.env(key, value);
        }
        let output = command.output().unwrap();
        let run = Run {
            code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8(output.stdout).unwrap(),
            stderr: String::from_utf8(output.stderr).unwrap(),
        };
        if run.code == 0
            && self.settle_first_checkpoints
            && let Some(at) = args
                .windows(2)
                .position(|pair| pair == ["session", "start"])
            && let Some(name) = args.get(at + 2)
        {
            self.settle_first_checkpoint(name);
        }
        run
    }

    /// Opens the first checkpoint of the session `name` just started, with
    /// the core's `checkpoint run`, and settles its one item, the friction
    /// question of a session that has done nothing yet, as `none`. It calls
    /// the core directly because the session's start instructions, which
    /// hold `orcnotes checkpoint run`, are still pending.
    pub fn settle_first_checkpoint(&self, name: &str) {
        use orcnotes_core::checkpoint::{self, ItemId, Outcome, Settle};
        let mut store = orcnotes_core::Store::open(&self.data).unwrap();
        store
            .write(|tx| {
                let row: i64 = tx.query_row(
                    "SELECT id FROM sessions WHERE name = ?1 ORDER BY id DESC LIMIT 1",
                    [name],
                    |row| row.get(0),
                )?;
                let session = orcnotes_core::session::get(tx, row)?;
                let workspace = orcnotes_core::workspace::list(tx)?
                    .into_iter()
                    .find(|workspace| workspace.id == session.workspace_id)
                    .expect("the session's workspace exists");
                let opened = checkpoint::run(tx, &workspace, &session)?;
                let ids = opened
                    .pending()
                    .map(|item| ItemId::parse(&item.id))
                    .collect::<orcnotes_core::Result<Vec<_>>>()?;
                let settle = Settle {
                    outcome: Outcome::NoFriction,
                    note: None,
                    follow_ups: None,
                };
                checkpoint::settle(tx, &workspace, &session, &ids, &settle)
            })
            .unwrap();
    }

    /// Runs the CLI in the repository.
    pub fn run(&self, args: &[&str]) -> Run {
        self.run_with(&self.repo, args, &[])
    }

    /// Runs the CLI in the repository and requires success.
    pub fn ok(&self, args: &[&str]) -> Run {
        let run = self.run(args);
        assert_eq!(
            run.code, 0,
            "orcnotes {args:?} failed: {}{}",
            run.stdout, run.stderr
        );
        run
    }

    /// Runs the CLI with `--json` in the repository and returns the envelope.
    pub fn json(&self, args: &[&str]) -> Value {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        self.run(&all).json()
    }

    /// Runs a write with `--session s1` and `--json`, requiring success.
    pub fn write(&self, args: &[&str]) -> Value {
        let mut all = vec!["--json", "--session", "s1"];
        all.extend_from_slice(args);
        let run = self.run(&all);
        assert_eq!(
            run.code, 0,
            "orcnotes {all:?} failed: {}{}",
            run.stdout, run.stderr
        );
        run.json()
    }

    /// Runs SQL directly on the environment's database, such as to age rows
    /// for a staleness rule. Opens the database the CLI already created.
    pub fn sql(&self, sql: &str) {
        // Through the core's store, whose connection has the functions the
        // schema's triggers call (schema 6).
        let store = orcnotes_core::Store::open(&self.data).unwrap();
        store.connection().execute_batch(sql).unwrap();
    }

    /// Raises every workspace's context-check thresholds far past what a
    /// test reaches, for tests of something else that make many writes
    /// (retro-findings FR-120).
    pub fn relax_context_check(&self) {
        self.sql(
            "UPDATE workspaces SET context_check_every = 1000000,
                    context_check_after_secs = 31536000;",
        );
    }

    /// Answers `session`'s context check as an agent that holds every
    /// instruction does: prints them, then answers `--have-all` with the last
    /// words of those it names.
    pub fn have_all(&self, session: &str) -> Run {
        let printed = self.json(&["--session", session, "session", "check"]);
        self.ok(&strs(
            &self.have_all_args(session, &printed["data"]["prove"]),
        ))
    }

    /// `session check --have-all` in `session`, with the last words of each
    /// instruction that `prove`, an array of IDs, names.
    pub fn have_all_args(&self, session: &str, prove: &Value) -> Vec<String> {
        let mut args: Vec<String> = ["--session", session, "session", "check", "--have-all"]
            .map(str::to_owned)
            .to_vec();
        for id in prove.as_array().into_iter().flatten() {
            let id = id.as_str().unwrap();
            args.push("--last-words".to_owned());
            args.push(format!("{id}={}", self.last_words(id)));
        }
        args
    }

    /// The last five words of the instruction `id` here.
    pub fn last_words(&self, id: &str) -> String {
        let listed = self.json(&["instructions", "list"]);
        let text = text_of(&listed["data"], id).unwrap_or_else(|| panic!("no {id} in {listed}"));
        let words: Vec<&str> = text
            .split_whitespace()
            .filter(|word| word.contains(char::is_alphanumeric))
            .collect();
        words[words.len().saturating_sub(5)..].join(" ")
    }

    /// A folder outside any repository.
    pub fn outside(&self) -> PathBuf {
        let dir = self.root.path().join("outside");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}

/// `args` as [`Env::run`] takes them.
pub fn strs(args: &[String]) -> Vec<&str> {
    args.iter().map(String::as_str).collect()
}

/// The text of the instruction `id`, wherever `listed` has it.
fn text_of(listed: &Value, id: &str) -> Option<String> {
    match listed {
        Value::Object(fields) if fields.get("id").is_some_and(|it| it == id) => {
            fields.get("text")?.as_str().map(str::to_owned)
        }
        Value::Object(fields) => fields.values().find_map(|it| text_of(it, id)),
        Value::Array(items) => items.iter().find_map(|it| text_of(it, id)),
        _ => None,
    }
}

/// The next step [`Env`] gives a command that needs one and leaves it out.
pub const NEXT_STEP: &str = "Carry on.";

/// The variables a run must not inherit from the developer's shell:
/// `ORCNOTES_SESSION`, and any variable from before the rename, which would
/// refuse every run with ENV_VAR_RENAMED.
pub fn inherited_variables() -> Vec<std::ffi::OsString> {
    let mut names: Vec<std::ffi::OsString> = ["ORCNOTES_SESSION", "CODEX_HOME", "GROK_HOME"]
        .map(Into::into)
        .into();
    names.extend(
        std::env::vars_os()
            .map(|(name, _)| name)
            .filter(|name| name.to_string_lossy().starts_with("ORNOTES_")),
    );
    names
}

/// The built `orcnotes` binary the tests run.
pub fn built_binary() -> PathBuf {
    assert_cmd::cargo::cargo_bin("orcnotes")
}

/// The binary's file name on this platform.
pub fn binary_name() -> String {
    format!("orcnotes{}", std::env::consts::EXE_SUFFIX)
}

/// Makes `link` a symbolic link to the file `target`.
/// Windows lets only an administrator, or anyone in Developer Mode, make one,
/// so a hard link stands in there.
pub fn link_file(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(target, link)
        .or_else(|_| std::fs::hard_link(target, link))
        .unwrap();
}

/// Makes `link` lead to the folder `target`: a symbolic link, or on Windows a
/// junction, which any account may make.
pub fn link_folder(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    {
        // `mklink` reads `/` as the start of a switch.
        let native = |path: &Path| path.display().to_string().replace('/', "\\");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(native(link))
            .arg(native(target))
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
    }
}

/// Removes the folder link [`link_folder`] made, and not what it leads to.
pub fn remove_link(link: &Path) {
    #[cfg(unix)]
    std::fs::remove_file(link).unwrap();
    #[cfg(windows)]
    std::fs::remove_dir(link).unwrap();
}

/// The texts of an envelope's due instructions.
pub fn instruction_texts(envelope: &Value) -> Vec<String> {
    envelope["instructions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|instruction| instruction["text"].as_str().unwrap().to_owned())
        .collect()
}

/// The snapshot field names with an underscore, which plain wording never
/// shows, that appear in `text`.
pub fn internal_fields_in(text: &str) -> Vec<&'static str> {
    FIELDS
        .into_iter()
        .filter(|field| field.contains('_') && text.contains(field))
        .collect()
}

/// A human note in the required shape, with `summary` under `## What this
/// is`, so notes written from different summaries differ.
pub fn noted(summary: &str) -> String {
    format!(
        "## What this is\n\n{summary}\n\n## What I need from you\n\nAn answer.\n\n## Why it needs you\n\nOnly a person can give it.\n\n## Options\n\n1. Yes.\n2. No.\n\n## My recommendation\n\nOption 1.\n\n## How to answer\n\nTell me in the chat.\n"
    )
}

/// `--human-notes` JSON such as `{"e1": "..."}` with each summary that isn't
/// blank made a note in the required shape. A blank summary stays blank, for
/// the tests of blank notes.
pub fn noted_json(json: &str) -> String {
    let summaries: serde_json::Map<String, Value> = serde_json::from_str(json).unwrap();
    let notes: serde_json::Map<String, Value> = summaries
        .into_iter()
        .map(|(id, summary)| {
            let summary = summary.as_str().unwrap();
            let note = if summary.trim().is_empty() {
                summary.to_owned()
            } else {
                noted(summary)
            };
            (id, Value::String(note))
        })
        .collect();
    Value::Object(notes).to_string()
}

/// `command` split into words as a POSIX shell splits it, for advice whose
/// words are single quoted, `'\''` standing for a quote inside one.
pub fn shell_words(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut started = false;
    let mut chars = command.chars();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                quoted = !quoted;
                started = true;
            }
            '\\' if !quoted => {
                if let Some(next) = chars.next() {
                    word.push(next);
                    started = true;
                }
            }
            ' ' if !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}

/// Adds `count` finished entries to `session` through the core, which
/// counts no session write, and returns their IDs.
pub fn finished_entries(env: &Env, session: &str, count: usize) -> Vec<String> {
    use orcnotes_core::entry::{self, NewEntry};
    use orcnotes_core::next_step::NextStep;
    let mut store = orcnotes_core::Store::open(&env.data).unwrap();
    store
        .write(|tx| {
            let workspace = orcnotes_core::workspace::list(tx)?.remove(0);
            let session = orcnotes_core::session::find(tx, &workspace, session)?;
            (0..count)
                .map(|index| {
                    let new = NewEntry {
                        title: format!("Finished {index}"),
                        workflow: "work".to_owned(),
                        status: "doing".to_owned(),
                        next_step: Some(NextStep::new(NEXT_STEP, "agent")?),
                        ..Default::default()
                    };
                    let added = entry::add(tx, &workspace, &session, &new)?;
                    entry::set_status_with(
                        tx,
                        &workspace,
                        &session,
                        &added.id,
                        "done",
                        Default::default(),
                    )?;
                    Ok(added.id)
                })
                .collect()
        })
        .unwrap()
}

/// Every operation `env` recorded, numbered as the service would.
pub fn recorded_operations(env: &Env) -> Vec<orcnotes::copies::Relayed> {
    let mut store = orcnotes_core::Store::open(&env.data).unwrap();
    let envelopes: Vec<orcnotes_core::sync::operation::Envelope> =
        store.read(orcnotes_core::sync::outbox::all).unwrap();
    envelopes
        .into_iter()
        .enumerate()
        .map(|(index, envelope)| orcnotes::copies::Relayed {
            seq: index as i64 + 1,
            received_at: "2026-12-03T10:00:00.000Z".to_owned(),
            envelope,
        })
        .collect()
}

/// Another machine that applied `operations` into its copy.
pub fn machine_with_copy(operations: &[orcnotes::copies::Relayed]) -> Env {
    let other = Env::new();
    other.ok(&["init"]);
    let applied = orcnotes::copies::apply(
        &other.data,
        "0193a1b2-0000-7000-8000-00000000000b",
        operations,
    )
    .unwrap();
    assert_eq!(applied.applied, operations.len());
    other
}
