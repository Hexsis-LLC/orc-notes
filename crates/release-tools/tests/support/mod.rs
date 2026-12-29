//! Shared by the release scripts' tests: a temporary folder with stand-ins
//! for `gh`, `ssh`, and `brew` first on `PATH`, so no test reaches GitHub,
//! reads the person's SSH folder, or touches the real Homebrew, and a way to
//! run a script there.

#![allow(dead_code)]

pub mod workflow;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The repository's root.
pub const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

const STAND_INS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/stand-ins");

/// A script under `scripts/release/`.
pub fn script(name: &str) -> PathBuf {
    Path::new(ROOT).join("scripts/release").join(name)
}

/// A temporary folder that holds the stand-ins' answers and their call log,
/// and a temporary `HOME`.
pub struct Sandbox {
    dir: tempfile::TempDir,
}

impl Sandbox {
    pub fn new() -> Sandbox {
        let sandbox = Sandbox {
            dir: tempfile::tempdir().unwrap(),
        };
        std::fs::create_dir_all(sandbox.home()).unwrap();
        sandbox
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    pub fn home(&self) -> PathBuf {
        self.path().join("home")
    }

    /// Writes one of the stand-ins' answers.
    pub fn answer(&self, name: &str, text: &str) {
        let path = self.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// Every call the stand-ins received, one per line.
    pub fn calls(&self) -> String {
        std::fs::read_to_string(self.path().join("calls")).unwrap_or_default()
    }

    /// A command running `script` with `args`, with the stand-ins first on
    /// `PATH`, the temporary `HOME`, and Git's global settings kept out.
    ///
    /// On Windows, Git Bash finds only the first folder of a `PATH` joined with
    /// `:`, and the real program where a second one holds the stand-in. So a
    /// test whose real program could change something outside this folder is
    /// `#[cfg(not(windows))]`.
    pub fn command(&self, script: &Path, args: &[&str]) -> Command {
        let mut command = Command::new("bash");
        command
            .arg(script)
            .args(args)
            .env("STAND_IN_DIR", self.path())
            .env("HOME", self.home())
            .env(
                "PATH",
                format!("{STAND_INS}:{}", std::env::var("PATH").unwrap()),
            )
            .env("GIT_CONFIG_GLOBAL", self.path().join("gitconfig"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "Release Tester")
            .env("GIT_AUTHOR_EMAIL", "tester@example.com")
            .env("GIT_COMMITTER_NAME", "Release Tester")
            .env("GIT_COMMITTER_EMAIL", "tester@example.com")
            .env_remove("TAURI_SIGNING_PRIVATE_KEY")
            .env_remove("TAURI_SIGNING_PRIVATE_KEY_PASSWORD")
            .env_remove("ORCNOTES_UPDATER_KEY")
            .env_remove("ORCNOTES_UPDATER_KEY_PASSWORD")
            .env_remove("RELEASE_DRY_RUN")
            .env_remove("RELEASE_PUBLIC_KEY_FILE")
            .env_remove("HOMEBREW_TAP_DEPLOY_KEY")
            .env_remove("TAP_REMOTE")
            .env_remove("GIT_SSH_COMMAND")
            .env_remove("GH_TOKEN")
            .env_remove("GITHUB_TOKEN")
            // The tests run in GitHub Actions too.
            .env_remove("GITHUB_RUN_ATTEMPT")
            .env_remove("GITHUB_RUN_ID")
            .env_remove("HOMEBREW_CACHE");
        command
    }
}

/// Fails the test unless `command` would find each of `programs` as the
/// stand-in in tests/support/stand-ins. A test whose script could change
/// something with the real program calls this before it runs the script.
pub fn finds_stand_ins(command: &Command, programs: &[&str]) {
    let path = command
        .get_envs()
        .find_map(|(name, value)| (name == "PATH").then_some(value?))
        .expect("the command has its own PATH");
    for program in programs {
        let found = Command::new("bash")
            .args(["-c", "command -v \"$1\"", "find", program])
            .env("PATH", path)
            .output()
            .unwrap();
        let found = String::from_utf8(found.stdout).unwrap();
        assert_eq!(
            Path::new(found.trim_end()),
            Path::new(STAND_INS).join(program),
            "the script would run another `{program}` than the stand-in"
        );
    }
}

/// Makes `tap.git` in the sandbox, a bare repository that stands in for the
/// Homebrew tap, holding a README.
pub fn make_tap(sandbox: &Sandbox) {
    let seed = sandbox.path().join("seed");
    std::fs::create_dir_all(&seed).unwrap();
    git(&seed, &["init", "-q", "-b", "main"]);
    std::fs::write(seed.join("README.md"), "# Hexsis tap\n").unwrap();
    git(&seed, &["add", "README.md"]);
    git(&seed, &["commit", "-q", "-m", "Add a README"]);
    git(
        sandbox.path(),
        &["clone", "-q", "--bare", "seed", "tap.git"],
    );
}

/// What a script printed and how it ended.
pub struct Run {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

impl From<Output> for Run {
    fn from(output: Output) -> Run {
        Run {
            success: output.status.success(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }
}

pub fn run(mut command: Command) -> Run {
    command.output().unwrap().into()
}

/// Runs `git` in `dir`, failing the test if it fails, and returns its output.
/// It reads no configuration of the person's, whose signing key or hooks a
/// commit would otherwise use.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Release Tester")
        .env("GIT_AUTHOR_EMAIL", "tester@example.com")
        .env("GIT_COMMITTER_NAME", "Release Tester")
        .env("GIT_COMMITTER_EMAIL", "tester@example.com")
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).into_owned()
}
