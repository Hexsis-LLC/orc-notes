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

    mod when_entry_list_runs_with_standard_output_closed {
        use super::*;

        fn act() -> Closed {
            run_with_closed_stdout(&setup(), &["entry", "list"])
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
    fn when_entry_list_runs_with_json_and_standard_output_closed_then_it_exits_1() {
        let closed = run_with_closed_stdout(&setup(), &["--json", "entry", "list"]);

        assert_eq!(closed.code, 1);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn when_entry_list_writes_to_a_full_device_then_it_exits_1() {
        let env = setup();
        let full = std::fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .unwrap();

        let closed = run_into(&env, &["entry", "list"], Stdio::from(full));

        assert_eq!(closed.code, 1);
    }
}

mod given_an_open_session_s1 {
    use super::*;

    mod when_an_entry_is_added_with_standard_output_closed {
        use super::*;

        fn act() -> (Env, Closed) {
            let env = Env::with_session();
            let closed = run_with_closed_stdout(&env, &ADD);
            (env, closed)
        }

        #[test]
        fn then_it_exits_1() {
            let (_, closed) = act();
            assert_eq!(closed.code, 1);
        }

        #[test]
        fn then_standard_error_says_the_output_couldnt_be_written() {
            let (_, closed) = act();
            assert!(
                closed
                    .stderr
                    .starts_with("error: couldn't write the output: "),
                "{}",
                closed.stderr
            );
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

/// The exit code and standard error of a run whose standard output failed.
struct Closed {
    code: i32,
    stderr: String,
}

/// Runs the CLI with standard output on a pipe whose read end is closed
/// before the CLI starts, so its first write fails with a broken pipe and
/// no timing can let it succeed.
fn run_with_closed_stdout(env: &Env, args: &[&str]) -> Closed {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    run_into(env, args, Stdio::from(writer))
}

/// Runs the CLI in the environment's repository with standard output sent
/// to `stdout`.
fn run_into(env: &Env, args: &[&str], stdout: Stdio) -> Closed {
    let output = Command::new(support::built_binary())
        .args(args)
        .current_dir(&env.repo)
        .env("ORNOTES_DATA_DIR", &env.data)
        .env("CLAUDE_CONFIG_DIR", &env.claude)
        .env("PATH", &env.bin)
        .env_remove("ORNOTES_SESSION")
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    Closed {
        code: output.status.code().unwrap_or(-1),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}
