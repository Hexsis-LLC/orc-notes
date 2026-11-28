//! Shared helpers for the CLI's integration tests: each test runs the built
//! binary against its own temporary data folder, Claude Code folder, and
//! repository.
#![allow(dead_code)]

use assert_cmd::Command;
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

/// A temporary environment: data folder, Claude Code folder, and a
/// repository (a folder with a `.git` directory).
pub struct Env {
    pub root: TempDir,
    pub data: PathBuf,
    pub claude: PathBuf,
    pub repo: PathBuf,
}

impl Env {
    pub fn new() -> Env {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        let claude = root.path().join("claude");
        let repo = root.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(&claude).unwrap();
        Env {
            root,
            data,
            claude,
            repo,
        }
    }

    /// A new environment whose repository is initialised from the baseline
    /// and has the session `s1` in `claude-code`.
    pub fn with_session() -> Env {
        let env = Env::new();
        env.ok(&["init"]);
        env.ok(&["session", "start", "s1", "--harness", "claude-code"]);
        env
    }

    pub fn command(&self, dir: &Path) -> Command {
        let mut command = Command::cargo_bin("ornotes").unwrap();
        command
            .current_dir(dir)
            .env("ORNOTES_DATA_DIR", &self.data)
            .env("CLAUDE_CONFIG_DIR", &self.claude)
            .env_remove("ORNOTES_SESSION");
        command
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

    /// A folder outside any repository.
    pub fn outside(&self) -> PathBuf {
        let dir = self.root.path().join("outside");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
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
