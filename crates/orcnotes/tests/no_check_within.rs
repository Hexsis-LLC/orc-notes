//! `workflow show` and `instructions` list a workflow's unfinished statuses
//! that have no check-within rule, with the command that sets one: an entry
//! in such a status never goes overdue (agent-paper-cuts FR-057, AC-053,
//! #65).

mod support;

use serde_json::{Value, json};
use support::advice::commands_in;
use support::sync_service::SyncService;
use support::{Env, linked, shell_words, strs};

/// The baseline's `work` statuses that no entry is finished in.
const UNFINISHED: [&str; 4] = ["todo", "doing", "waiting", "needs-human"];

/// Gives `status` of the workflow `work` a rule of 3 hours.
fn rule(env: &Env, status: &str) {
    env.write(&[
        "workflow",
        "status",
        "set",
        "work",
        status,
        "--check-within",
        "3h",
    ]);
}

/// `work` as `instructions` gives it.
fn in_instructions(env: &Env) -> Value {
    let view = env.json(&["instructions", "--harness", "claude-code"]);
    let workflows = view["data"]["workflows"].as_array().unwrap().clone();
    let work = workflows.into_iter().find(|it| it["name"] == "work");
    work.unwrap()
}

/// The commands in `text` that set a check-within rule.
fn setting_a_rule(text: &str) -> Vec<String> {
    commands_in(text)
        .into_iter()
        .filter(|command| command.contains("--check-within"))
        .collect()
}

/// `command` with a status, a duration, and s1 in its places.
fn filled(command: &str, status: &str) -> Vec<String> {
    shell_words(command)[1..]
        .iter()
        .map(|word| match word.as_str() {
            "<status>" => status.to_owned(),
            "<duration>" => "3h".to_owned(),
            "<name>" => "s1".to_owned(),
            word => word.to_owned(),
        })
        .collect()
}

mod given_a_new_workspace {
    use super::*;

    #[test]
    fn when_a_workflow_is_shown_then_json_lists_every_unfinished_status() {
        let shown = Env::with_session().json(&["workflow", "show", "work"]);
        assert_eq!(
            shown["data"]["workflow"]["no_check_within"],
            json!(UNFINISHED)
        );
    }

    #[test]
    fn when_the_instructions_are_shown_then_json_lists_every_unfinished_status() {
        let work = in_instructions(&Env::with_session());
        assert_eq!(work["no_check_within"], json!(UNFINISHED));
    }

    #[test]
    fn when_a_workflow_is_shown_then_the_text_names_them() {
        let shown = Env::with_session().ok(&["workflow", "show", "work"]);
        assert!(
            shown.stdout.contains(
                "no check-within rule, so never overdue: todo, doing, waiting, needs-human;"
            ),
            "{}",
            shown.stdout
        );
    }

    #[test]
    fn when_a_workflow_is_shown_then_the_command_it_gives_sets_a_rule() {
        let env = Env::with_session();
        let shown = env.ok(&["workflow", "show", "work"]);
        let [command] = setting_a_rule(&shown.stdout).try_into().unwrap();
        env.ok(&strs(&filled(&command, "todo")));
        let shown = env.json(&["workflow", "show", "work"]);
        assert_eq!(
            shown["data"]["workflow"]["no_check_within"],
            json!(["doing", "waiting", "needs-human"])
        );
    }

    #[test]
    fn when_the_instructions_are_shown_then_each_workflow_gives_its_command() {
        let shown = Env::with_session().ok(&["instructions", "--harness", "claude-code"]);
        let named: Vec<String> = setting_a_rule(&shown.stdout)
            .iter()
            .map(|command| shell_words(command)[4].clone())
            .collect();
        assert_eq!(named, ["work", "question", "check"]);
    }

    #[test]
    fn when_the_instructions_of_a_session_are_shown_then_the_command_names_it() {
        let shown = Env::with_session().ok(&["instructions", "--session", "s1"]);
        let commands = setting_a_rule(&shown.stdout);
        assert!(
            commands.len() == 3 && commands.iter().all(|it| it.ends_with("--session s1")),
            "{commands:?}"
        );
    }
}

mod given_a_workflow_whose_unfinished_statuses_all_have_a_rule {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        for status in UNFINISHED {
            rule(&env, status);
        }
        env
    }

    #[test]
    fn when_it_is_shown_then_json_lists_none() {
        let shown = setup().json(&["workflow", "show", "work"]);
        assert_eq!(shown["data"]["workflow"]["no_check_within"], json!([]));
    }

    #[test]
    fn when_it_is_shown_then_the_text_says_nothing_of_it() {
        let shown = setup().ok(&["workflow", "show", "work"]);
        assert!(
            !shown.stdout.contains("no check-within rule"),
            "{}",
            shown.stdout
        );
    }

    #[test]
    fn when_a_rule_is_cleared_then_that_status_is_listed_again() {
        let env = setup();
        let clear = ["workflow", "status", "set", "work", "doing"];
        env.write(&[&clear[..], &["--clear-check-within"]].concat());
        assert_eq!(in_instructions(&env)["no_check_within"], json!(["doing"]));
    }
}

// Only that machine can change its workflows, so there's no command to run.
mod given_another_machines_workflow {
    use super::*;

    fn act() -> String {
        let service = SyncService::start();
        let _mac = linked::working(&service, "mac", None);
        let pc = linked::checkout(&service, "pc", None);
        pc.ok(&["sync", "now"]);
        let copy = ["--workspace", "repo", "--machine", "mac"];
        let shown = pc.ok(&[&["workflow", "show", "work"], &copy[..]].concat());
        shown.stdout
    }

    #[test]
    fn when_it_is_shown_then_the_statuses_are_named_with_no_command() {
        let shown = act();
        assert!(
            shown.contains("no check-within rule, so never overdue: todo,")
                && setting_a_rule(&shown).is_empty(),
            "{shown}"
        );
    }
}

/// A status whose name starts with `-` would be read as a flag.
mod given_a_status_whose_name_starts_with_a_dash {
    use super::*;

    #[test]
    fn when_its_workflow_is_shown_then_the_command_it_gives_sets_its_rule() {
        let env = Env::with_session();
        let add = ["workflow", "status", "add", "--group", "in_progress"];
        env.ok(&[&add[..], &["--session", "s1", "--", "work", "-held"]].concat());
        let shown = env.ok(&["workflow", "show", "work"]);
        let [command] = setting_a_rule(&shown.stdout).try_into().unwrap();
        env.ok(&strs(&filled(&command, "-held")));
        let shown = env.json(&["workflow", "show", "work"]);
        assert_eq!(
            shown["data"]["workflow"]["no_check_within"],
            json!(UNFINISHED)
        );
    }
}
