//! FR-010, AC-013: when standard output can't be written, the CLI exits 1
//! and says so on standard error, even after a write has committed.

mod support;

use std::process::{Command, Stdio};
use support::Env;

const ADD: [&str; 9] = [
    "--session",
    "s1",
    "entry",
    "add",
    "Ship",
    "--workflow",
    "work",
    "--status",
    "todo",
];

mod given_a_workspace_with_an_entry {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        env.ok(&ADD);
        env
    }

    mod when_entry_list_runs_with_standard_output_read_only {
        use super::*;

        fn act() -> Failed {
            run_with_read_only_stdout(&setup(), &["entry", "list"])
        }

        #[test]
        fn then_it_exits_1() {
            assert_eq!(act().code, 1);
        }

        #[test]
        fn then_standard_error_says_the_output_couldnt_be_written() {
            let stderr = act().stderr;
            assert!(
                stderr.starts_with("error: couldn't write the output: "),
                "{stderr}"
            );
        }

        #[test]
        fn then_it_doesnt_panic() {
            let stderr = act().stderr;
            assert!(!stderr.contains("panicked"), "{stderr}");
        }
    }

    #[test]
    fn when_entry_list_runs_with_json_and_standard_output_read_only_then_it_exits_1() {
        let failed = run_with_read_only_stdout(&setup(), &["--json", "entry", "list"]);

        assert_eq!(failed.code, 1);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn when_entry_list_writes_to_a_full_device_then_it_exits_1() {
        let env = setup();
        let full = std::fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .unwrap();

        let failed = run_into(&env, &["entry", "list"], Stdio::from(full));

        assert_eq!(failed.code, 1);
    }
}

mod given_an_open_session_s1 {
    use super::*;

    mod when_an_entry_is_added_with_standard_output_read_only {
        use super::*;

        fn act() -> (Env, Failed) {
            let env = Env::with_session();
            let failed = run_with_read_only_stdout(&env, &ADD);
            (env, failed)
        }

        #[test]
        fn then_it_exits_1() {
            let (_, failed) = act();
            assert_eq!(failed.code, 1);
        }

        #[test]
        fn then_standard_error_says_the_output_couldnt_be_written() {
            let (_, failed) = act();
            assert!(
                failed
                    .stderr
                    .starts_with("error: couldn't write the output: "),
                "{}",
                failed.stderr
            );
        }

        // The write went through, so it wasn't refused (agent-paper-cuts
        // FR-010).
        #[test]
        fn then_standard_error_doesnt_say_it_was_refused() {
            let (_, failed) = act();
            assert!(!failed.stderr.contains("REFUSED"), "{}", failed.stderr);
        }

        #[test]
        fn then_the_committed_entry_is_kept() {
            let (env, _) = act();
            let listed = env.json(&["entry", "list"]);
            let titles: Vec<&str> = listed["data"]["entries"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|entry| entry["title"].as_str())
                .collect();
            assert!(titles.contains(&"Ship"), "{titles:?}");
        }
    }
}

// In text mode a refusal reaches standard error even when writing its
// notices to standard output fails (FR-010, AC-013).
mod given_a_skill_refresh_due {
    use super::*;

    /// A workspace with the session s1 whose installed skill an older CLI
    /// wrote, so the next command refreshes it and prints a notice.
    fn setup() -> Env {
        let env = Env::with_session();
        std::fs::write(
            env.claude.join("skills").join("orcnotes").join("SKILL.md"),
            "---\nname: orcnotes\ndescription: An older skill.\n---\nAn older body.\n<!-- orcnotes-skill-version: 0.0.0-old -->\n",
        )
        .unwrap();
        env
    }

    mod when_a_refused_read_runs_in_text_mode_with_standard_output_read_only {
        use super::*;

        fn act() -> Failed {
            run_with_read_only_stdout(&setup(), &["entry", "show", "e9"])
        }

        #[test]
        fn then_it_exits_1() {
            assert_eq!(act().code, 1);
        }

        #[test]
        fn then_standard_error_holds_the_refusal() {
            let stderr = act().stderr;
            assert!(stderr.starts_with("error: no entry is e9"), "{stderr}");
        }

        #[test]
        fn then_standard_error_then_says_the_output_couldnt_be_written() {
            let stderr = act().stderr;
            assert!(
                stderr.contains("\nerror: couldn't write the output: "),
                "{stderr}"
            );
        }

        #[test]
        fn then_standard_error_ends_by_saying_nothing_was_changed() {
            let stderr = act().stderr;
            assert!(
                stderr.ends_with("\nREFUSED ENTRY_NOT_FOUND: nothing was changed.\n"),
                "{stderr}"
            );
        }
    }
}

/// The exit code and standard error of a run whose standard output failed.
struct Failed {
    code: i32,
    stderr: String,
}

/// Runs the CLI with standard output on a file opened only for reading, so
/// every write to it fails at once, with no other process or timing
/// involved.
fn run_with_read_only_stdout(env: &Env, args: &[&str]) -> Failed {
    let path = env.root.path().join("read-only-stdout");
    std::fs::write(&path, "").unwrap();
    let read_only = std::fs::File::open(&path).unwrap();
    run_into(env, args, Stdio::from(read_only))
}

/// Runs the CLI in the environment's repository with standard output sent
/// to `stdout`.
fn run_into(env: &Env, args: &[&str], stdout: Stdio) -> Failed {
    let output = Command::new(support::built_binary())
        .args(env.args_with_next_step(args))
        .current_dir(&env.repo)
        .env("ORCNOTES_DATA_DIR", &env.data)
        .env("CLAUDE_CONFIG_DIR", &env.claude)
        .env("HOME", env.home())
        .env("USERPROFILE", env.home())
        .env_remove("CODEX_HOME")
        .env_remove("GROK_HOME")
        .env("PATH", &env.bin)
        .env_remove("ORCNOTES_SESSION")
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    Failed {
        code: output.status.code().unwrap_or(-1),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}
