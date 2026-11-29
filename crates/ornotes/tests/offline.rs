//! No refusal depends on the network (FR-008, NFR-003): the skill gate and
//! acknowledgements read only files and the database. macOS's
//! `sandbox-exec` runs the CLI with every network operation denied, so a
//! command that needed the network would fail.
#![cfg(target_os = "macos")]

mod support;

use std::process::Command;
use support::{Env, Run};

mod given_a_process_with_the_network_denied {
    use super::*;

    // From no skill to a session write: install and acknowledge the skill,
    // initialise, start a session, acknowledge its start instruction, write,
    // and read.
    fn act() -> Vec<(String, i32)> {
        let env = Env::without_skill();
        let steps: &[&[&str]] = &[
            &["skills", "install"],
            &["skills", "ack"],
            &["skills", "status"],
            &["init"],
            &["session", "start", "s1", "--harness", "claude-code"],
            &["--session", "s1", "instructions", "ack", "i1"],
            &["--session", "s1", "log", "add", "Offline."],
            &["log"],
        ];
        steps
            .iter()
            .map(|args| (args.join(" "), offline(&env, args).code))
            .collect()
    }

    #[test]
    fn when_the_skill_gate_and_acknowledgements_run_then_every_command_succeeds() {
        let failed: Vec<(String, i32)> = act().into_iter().filter(|(_, code)| *code != 0).collect();
        assert!(failed.is_empty(), "failed offline: {failed:?}");
    }
}

/// A sandbox profile that allows everything but the network.
const NO_NETWORK: &str = "(version 1)(allow default)(deny network*)";

/// Runs the CLI in the repository under `sandbox-exec` with no network.
fn offline(env: &Env, args: &[&str]) -> Run {
    let output = Command::new("/usr/bin/sandbox-exec")
        .args(["-p", NO_NETWORK])
        .arg(support::built_binary())
        .args(args)
        .current_dir(&env.repo)
        .env("ORNOTES_DATA_DIR", &env.data)
        .env("CLAUDE_CONFIG_DIR", &env.claude)
        .env("PATH", &env.bin)
        .env_remove("ORNOTES_SESSION")
        .output()
        .unwrap();
    Run {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}
