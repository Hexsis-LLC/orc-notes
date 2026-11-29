//! Shared helpers for the CLI's integration tests: each test runs the built
//! binary against its own temporary data folder, Claude Code folder, PATH,
//! and repository.
#![allow(dead_code)]

use assert_cmd::Command;
use ornotes_core::version::FIELDS;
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
/// directory). The `bin` folder's `ornotes` links to the built binary, so
/// every run is the installed CLI unless a test sets PATH itself. Both
/// folders are always set, so every run also passes the installed-CLI check.
pub struct Env {
    pub root: TempDir,
    pub data: PathBuf,
    pub claude: PathBuf,
    pub bin: PathBuf,
    pub repo: PathBuf,
}

impl Env {
    /// A new environment with the skill installed and acknowledged, so writes
    /// pass the skill gate.
    pub fn new() -> Env {
        let env = Env::without_skill();
        env.ok(&["skills", "install"]);
        env.ok(&["skills", "ack"]);
        env
    }

    /// A new environment with no copy of the skill installed, for the tests
    /// of the skill itself.
    pub fn without_skill() -> Env {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        let claude = root.path().join("claude");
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
        let mut command = Command::cargo_bin("ornotes").unwrap();
        command
            .current_dir(dir)
            .env("ORNOTES_DATA_DIR", &self.data)
            .env("CLAUDE_CONFIG_DIR", &self.claude)
            .env("PATH", &self.bin)
            .env_remove("ORNOTES_SESSION");
        command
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

    /// Runs the CLI in `dir` with extra environment variables.
    pub fn run_with(&self, dir: &Path, args: &[&str], envs: &[(&str, &str)]) -> Run {
        let mut command = self.command(dir);
        command.args(args);
        for (key, value) in envs {
            command.env(key, value);
        }
        let output = command.output().unwrap();
        Run {
            code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8(output.stdout).unwrap(),
            stderr: String::from_utf8(output.stderr).unwrap(),
        }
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
            "ornotes {args:?} failed: {}{}",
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
            "ornotes {all:?} failed: {}{}",
            run.stdout, run.stderr
        );
        run.json()
    }

    /// Runs SQL directly on the environment's database, such as to age rows
    /// for a staleness rule. Opens the database the CLI already created.
    pub fn sql(&self, sql: &str) {
        let conn = rusqlite::Connection::open(self.data.join("ornotes.db")).unwrap();
        conn.execute_batch(sql).unwrap();
    }

    /// A folder outside any repository.
    pub fn outside(&self) -> PathBuf {
        let dir = self.root.path().join("outside");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}

/// The built `ornotes` binary the tests run.
pub fn built_binary() -> PathBuf {
    assert_cmd::cargo::cargo_bin("ornotes")
}

/// The binary's file name on this platform.
pub fn binary_name() -> String {
    format!("ornotes{}", std::env::consts::EXE_SUFFIX)
}

/// Makes `link` a symbolic link to the file `target`.
pub fn link_file(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(target, link).unwrap();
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
