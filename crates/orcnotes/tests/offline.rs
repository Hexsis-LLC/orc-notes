//! No refusal depends on the network (FR-008, NFR-003): the skill gate,
//! acknowledgements, next steps, follow-ups, checkpoints, and friction read
//! only files and the database (tracking-health NFR-002, AC-049). macOS's
//! `sandbox-exec` runs the CLI with every network operation denied, so a
//! command that needed the network would fail.
#![cfg(target_os = "macos")]

mod support;

use std::process::Command;
use support::{Env, Run};

mod given_a_process_with_the_network_denied {
    use super::*;

    // From no skill to a session write: install and acknowledge the skill,
    // initialise, start a session, acknowledge its start instruction, open a
    // checkpoint and settle it after recording friction, write an entry,
    // change its next step, log a line with a follow-up, bring the friction
    // key due and settle it, and read.
    fn act() -> Vec<(String, i32)> {
        let env = Env::without_skill();
        let steps: &[&[&str]] = &[
            &["skills", "install", "--all"],
            &["skills", "ack"],
            &["skills", "status"],
            &["init"],
            &["session", "start", "s1", "--harness", "claude-code"],
            &["--session", "s1", "instructions", "ack", "i1"],
            &["--session", "s1", "checkpoint", "run"],
            &[
                "--session",
                "s1",
                "friction",
                "add",
                "tool-gap",
                "--key",
                "tool-gap:offline",
                "--note",
                "no network",
            ],
            &[
                "--session",
                "s1",
                "checkpoint",
                "settle",
                "c1.1",
                "--outcome",
                "recorded",
            ],
            &[
                "--session",
                "s1",
                "entry",
                "add",
                "Work offline",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--next-step",
                "Start it.",
                "--next-by",
                "agent",
            ],
            &[
                "--session",
                "s1",
                "entry",
                "next",
                "e1",
                "--next-step",
                "Finish it.",
                "--next-by",
                "agent",
            ],
            &[
                "--session",
                "s1",
                "log",
                "add",
                "Offline, will check later.",
                "--entry",
                "e1",
                "--follow-up",
                "Check later",
                "--follow-up-next",
                "Check it.",
                "--follow-up-by",
                "agent",
                "--follow-up-workflow",
                "check",
                "--follow-up-status",
                "todo",
            ],
            &[
                "--session",
                "s1",
                "friction",
                "add",
                "tool-gap",
                "--key",
                "tool-gap:offline",
            ],
            &[
                "--session",
                "s1",
                "friction",
                "add",
                "tool-gap",
                "--key",
                "tool-gap:offline",
            ],
            &[
                "--session",
                "s1",
                "friction",
                "settle",
                "tool-gap:offline",
                "--outcome",
                "surfaced",
                "--note",
                "told the user",
            ],
            // retro-findings NFR-002: the commands it added read no network.
            &[
                "--session",
                "s1",
                "entry",
                "checklist",
                "add",
                "e1",
                "Check it offline",
            ],
            &[
                "--session",
                "s1",
                "entry",
                "checklist",
                "tick",
                "e1",
                "1",
                "--evidence",
                "Checked.",
            ],
            &[
                "--session",
                "s1",
                "entry",
                "touch",
                "e1",
                "--note",
                "Waiting.",
                "--revisit",
                "2d",
            ],
            &["--session", "s1", "retro"],
            &[
                "--session",
                "s1",
                "retro",
                "record",
                "--summary",
                "Nothing slipped offline.",
            ],
            &["friction", "list"],
            &["--session", "s1", "checkpoint", "list"],
            &["log"],
        ];
        steps
            .iter()
            .map(|args| (args.join(" "), offline(&env, args).code))
            .collect()
    }

    #[test]
    fn when_the_skill_gate_acknowledgements_and_tracking_health_commands_run_then_every_command_succeeds()
     {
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
        .env("ORCNOTES_DATA_DIR", &env.data)
        .env("CLAUDE_CONFIG_DIR", &env.claude)
        .env("HOME", env.home())
        .env("USERPROFILE", env.home())
        .env_remove("CODEX_HOME")
        .env_remove("GROK_HOME")
        .env("PATH", &env.bin)
        .env_remove("ORCNOTES_SESSION")
        .output()
        .unwrap();
    Run {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}
