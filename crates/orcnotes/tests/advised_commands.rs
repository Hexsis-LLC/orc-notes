//! Every command Orc Notes prints or returns runs as printed, whatever the
//! names in it hold (agent-paper-cuts FR-020, FR-023, AC-020). It walks the
//! refusals, notices, checkpoint items, and JSON of a session named
//! `-Release 0.9`, whose workflow, statuses, and machines have names a shell
//! would read as something else, and runs each command they give through a
//! shell. `advice_is_built` holds the rest: that nothing builds one by hand.
#![cfg(unix)]

mod support;

use orcnotes_core::renamed::shell_word;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use support::Env;
use support::advice::{
    Seen, commands_in, filled, mentions, parse_error, placeholder, shell_arguments,
};
use support::linked::{ORIGIN, checkout, working};
use support::sync_service::SyncService;

const SESSION: &str = "-Release 0.9";
const OTHER: &str = "-it's \"$(: > ran)\" `: > ran`";
const DELETED: &str = "-gone; : > ran";
const WORKFLOW: &str = "-Q & A's $(: > ran)";
const TODO: &str = "-to do `: > ran`";
const DOING: &str = "-doing $HOME";
const REVIEW: &str = "-in review; : > ran";
const DONE: &str = "-done | : > ran";
/// No friction key can need quoting: it holds only lowercase letters,
/// digits, `-`, `.`, `:`, and `/`, and starts with a letter or digit.
const KEY: &str = "build/quote-in.log:text";
const MACHINE: &str = "-Ana's $(: > ran) Mac";
const BUILD_BOX: &str = "-box; : > ran";
const UNKNOWN: &str = "-no such $(: > ran)";

const ACTING: &str = "--session=-Release 0.9";

mod given_a_session_workflow_and_machines_whose_names_need_quoting {
    use super::*;

    mod when_the_refusals_notices_and_reads_are_walked {
        use super::*;

        fn act() -> &'static Walked {
            static WALKED: OnceLock<Walked> = OnceLock::new();
            WALKED.get_or_init(walk)
        }

        #[test]
        fn then_every_command_parses_as_a_shell_splits_it() {
            assert_eq!(act().unparsed().join("\n"), "");
        }

        #[test]
        fn then_nothing_in_a_name_runs_as_code() {
            assert_eq!(act().run_as_code().join("\n"), "");
        }

        #[test]
        fn then_no_json_field_that_is_a_command_wraps_it_in_backticks() {
            assert_eq!(act().wrapped, BTreeSet::new());
        }

        #[test]
        fn then_each_command_that_names_something_finds_it() {
            assert_eq!(act().lost().join("\n"), "");
        }

        #[test]
        fn then_each_awkward_name_is_in_some_command() {
            let missing: Vec<&str> = [SESSION, OTHER, DELETED, WORKFLOW, TODO, DOING, DONE, KEY]
                .into_iter()
                .filter(|name| {
                    !act()
                        .commands
                        .iter()
                        .any(|command| command.contains(&shell_word(name)))
                })
                .collect();
            assert!(missing.is_empty(), "in no command: {missing:?}");
        }
    }
}

mod given_a_checkpoint_item_of_each_kind {
    use super::*;
    use orcnotes_core::checkpoint::{ItemKind, Ways, ways_text};

    #[test]
    fn then_every_way_to_settle_it_parses_in_the_session() {
        let dir = tempfile::tempdir().unwrap();
        let mut wrong = Vec::new();
        for kind in ItemKind::ALL {
            for needs_next_step in [false, true] {
                let ways = Ways::of(kind, "c1.1", Some("e1"), SESSION, needs_next_step);
                let text = ways_text(kind, &ways.settle, &ways.alternatives, SESSION);
                let returned = [vec![ways.settle], ways.alternatives, commands_in(&text)].concat();
                wrong.extend(
                    returned
                        .iter()
                        .filter_map(|way| parse_error(way, dir.path())),
                );
            }
        }
        assert_eq!(wrong.join("\n"), "");
    }
}

/// The prompt the app gives to copy.
mod given_the_setup_prompt_for_a_harness_and_a_session_whose_names_need_quoting {
    use super::*;
    use orcnotes_core::setup_prompt::{SetupOptions, setup_prompt};

    fn act() -> Vec<String> {
        let prompt = setup_prompt(&SetupOptions {
            harness: "pi-agent".to_owned(),
            harness_name: Some("-Pi's & Agent".to_owned()),
            repository: None,
            session: Some(SESSION.to_owned()),
            repository_rule: true,
        });
        commands_in(&prompt.unwrap())
    }

    #[test]
    fn then_every_command_in_it_parses_as_a_shell_splits_it() {
        let dir = tempfile::tempdir().unwrap();
        let wrong: Vec<String> = act()
            .iter()
            .filter(|command| !command.starts_with(&format!("orcnotes {}", orcnotes_core::VERSION)))
            .filter(|command| *command != "orcnotes --version")
            .filter_map(|command| parse_error(command, dir.path()))
            .collect();
        assert_eq!(wrong.join("\n"), "");
    }

    #[test]
    fn then_the_command_that_starts_the_session_names_it() {
        let start = "orcnotes session start --harness pi-agent -- '-Release 0.9'";
        assert!(act().iter().any(|command| command == start), "{:?}", act());
    }
}

mod given_another_machine_whose_name_needs_quoting {
    use super::*;

    mod when_the_refusals_and_notices_about_its_work_are_walked {
        use super::*;

        fn act() -> &'static Walked {
            static WALKED: OnceLock<Walked> = OnceLock::new();
            WALKED.get_or_init(walk_another_machines_work)
        }

        #[test]
        fn then_every_command_parses_as_a_shell_splits_it() {
            assert_eq!(act().unparsed().join("\n"), "");
        }

        #[test]
        fn then_no_json_field_that_is_a_command_wraps_it_in_backticks() {
            assert_eq!(act().wrapped, BTreeSet::new());
        }

        #[test]
        fn then_each_command_that_names_something_finds_it() {
            assert_eq!(act().lost().join("\n"), "");
        }

        #[test]
        fn then_nothing_in_a_name_runs_as_code() {
            assert_eq!(act().run_as_code().join("\n"), "");
        }

        #[test]
        fn then_the_commands_that_read_join_or_change_it_name_the_machine() {
            for head in [
                "orcnotes entry list ",
                "orcnotes session show ",
                "orcnotes workspace link ",
                "orcnotes instructions edit ",
            ] {
                let mut commands = act().commands.iter();
                assert!(
                    commands.any(|command| command.starts_with(head)
                        && command.contains(r"-Ana'\''s $(: > ran) Mac'")),
                    "{head}: {:#?}",
                    act().commands
                );
            }
        }
    }
}

/// What a walk found.
struct Walked {
    _env: Env,
    commands: BTreeSet<String>,
    wrapped: BTreeSet<String>,
    /// Each command run where the walk met it, with the code it was refused
    /// with, or nothing.
    runs: Vec<(String, String)>,
    empty: tempfile::TempDir,
}

impl Walked {
    /// The commands a shell doesn't split into arguments the CLI takes.
    fn unparsed(&self) -> Vec<String> {
        self.commands
            .iter()
            .filter_map(|command| parse_error(command, self.empty.path()))
            .collect()
    }

    /// The commands a shell runs something else for too: each awkward name
    /// makes the file `ran` with only what the shell itself has.
    fn run_as_code(&self) -> Vec<String> {
        let ran = |command: &&String| {
            let dir = tempfile::tempdir().unwrap();
            shell_arguments(&filled(command, placeholder), dir.path());
            std::fs::read_dir(dir.path()).unwrap().count() > 0
        };
        self.commands.iter().filter(ran).cloned().collect()
    }

    /// The commands that, run as printed, were refused as misread or as
    /// naming something that isn't there.
    fn lost(&self) -> Vec<String> {
        self.runs
            .iter()
            .filter(|(_, code)| code == "USAGE" || code.ends_with("_NOT_FOUND"))
            .map(|(command, code)| format!("{code}: {command}"))
            .collect()
    }
}

/// Meets each refusal, notice, and read in turn, and runs every command it
/// gives on a copy of the data at that moment.
struct Walk {
    env: Env,
    dir: PathBuf,
    commands: BTreeSet<String>,
    wrapped: BTreeSet<String>,
    runs: Vec<(String, String)>,
}

impl Walk {
    fn see(&mut self, args: &[&str]) {
        let mut seen = Seen::default();
        seen.see_in(&self.env, &self.dir, args);
        self.wrapped.extend(seen.wrapped);
        for command in seen.commands {
            if self.commands.insert(command.clone()) && !mentions(&command) {
                let code = run_on_a_copy(&self.env, &self.dir, &command);
                self.runs.push((command, code));
            }
        }
    }

    fn of(env: Env, dir: PathBuf) -> Walk {
        Walk {
            env,
            dir,
            commands: BTreeSet::new(),
            wrapped: BTreeSet::new(),
            runs: Vec::new(),
        }
    }

    fn done(self) -> Walked {
        Walked {
            commands: self.commands,
            wrapped: self.wrapped,
            runs: self.runs,
            _env: self.env,
            empty: tempfile::tempdir().unwrap(),
        }
    }

    /// [`Walk::see`] in the session `-Release 0.9`.
    fn act(&mut self, args: &[&str]) {
        self.see(&[&[ACTING], args].concat());
    }

    /// Runs `args`, which must succeed, without keeping what they print.
    fn ok(&self, args: &[&str]) {
        self.env.ok(args);
    }
}

fn walk() -> Walked {
    let env = named_awkwardly();
    let dir = env.repo.clone();
    let mut walk = Walk::of(env, dir);
    for args in [
        // Sessions.
        vec!["session", "start", "--harness", "codex", "--", SESSION],
        vec!["session", "show", "--", SESSION],
        vec!["session", "resume", "--", SESSION],
        vec!["session", "show", "--", UNKNOWN],
        vec!["session", "start", "--harness", "codex", "--", DELETED],
        vec!["session", "show", "--", DELETED],
        vec!["session", "delete", "--reason", "Old.", "--", OTHER],
        vec!["session", "resume", "--", OTHER],
        vec!["session", "close", "--", SESSION],
        vec!["session", "resume", "--harness", "pi", "--", SESSION],
        vec!["session", "list", "--all"],
        // Reads of names nothing has.
        vec!["workflow", "show", "--", UNKNOWN],
        vec!["entry", "list", "--workspace", "nowhere"],
        vec!["entry", "list", &format!("--workspace={UNKNOWN}")],
        vec!["entry", "show", "e99"],
        vec!["entry", "show", "orcnotes://repo/entry/e1?x=$(: > ran)"],
        vec!["instructions", "pending"],
        vec!["friction", "list"],
        vec!["waiting"],
        vec!["retro"],
    ] {
        walk.see(&args);
    }
    for args in [
        vec![
            "log",
            "add",
            "A line.",
            "--entry",
            "e1",
            "--entry",
            "e2",
            "--next-step",
            "x",
            "--next-by",
            "agent",
        ],
        vec![
            "log",
            "add",
            "A line.",
            "--next-step",
            "x",
            "--next-by",
            "agent",
        ],
        // Entries: next steps, reasons, transitions, notes, links.
        vec!["entry", "status", "e1", "--", DOING],
        vec!["entry", "status", "e1", "--", DONE],
        vec!["entry", "status", "e1", "--", UNKNOWN],
        vec![
            "entry",
            "status",
            "e1",
            "--next-step",
            "x",
            "--next-by",
            "agent",
            "--",
            REVIEW,
        ],
        vec![
            "entry",
            "add",
            "T",
            &flagged("workflow", WORKFLOW),
            &flagged("status", DONE),
        ],
        vec![
            "entry",
            "add",
            "T",
            &flagged("workflow", WORKFLOW),
            &flagged("status", TODO),
        ],
        vec![
            "entry",
            "workflow",
            "e1",
            &flagged("status", TODO),
            "--",
            WORKFLOW,
        ],
        vec![
            "entry",
            "workflow",
            "e2",
            &flagged("status", DOING),
            "--",
            WORKFLOW,
        ],
        vec!["entry", "edit", "e3", "--append", "More."],
        vec!["entry", "edit", "e4", "--append", "More."],
        vec!["entry", "edit", "e5", "--append", "More."],
        vec![
            "entry",
            "next",
            "e5",
            "--next-step",
            "x",
            "--next-by",
            "agent",
        ],
        vec!["entry", "reopen", "e5", "--reason", "Back."],
        vec!["entry", "checklist", "tick", "e1", "9", "--evidence", "x"],
        vec!["entry", "touch", "e5", "--note", "x"],
        vec![
            "entry",
            "next",
            "e1",
            "--next-step",
            "x",
            "--next-by",
            "agent",
            &flagged("runs-on", UNKNOWN),
        ],
        vec![
            "entry",
            "next",
            "e1",
            "--next-step",
            "Ask the user to pick.",
            "--next-by",
            "human",
        ],
        vec!["entry", "delete", "e1", "--reason", "x"],
        vec![
            "entry",
            "move",
            "e3",
            &flagged("to-session", SESSION),
            "--reason",
            "x",
        ],
        vec![
            "entry",
            "move",
            "e3",
            &flagged("to-session", OTHER),
            "--reason",
            "x",
        ],
        vec!["entry", "deadline", "set", "e1", "30d"],
        vec!["entry", "restore", "e6", "--reason", "x"],
        vec!["entry", "edit", "e6", "--append", "x"],
        vec!["entry", "keep-finished", "--reason", "x"],
        // Workflows.
        vec!["workflow", "status", "remove", "--", WORKFLOW, DONE],
        vec!["workflow", "status", "remove", "--", WORKFLOW, DOING],
        vec!["workflow", "status", "remove", "--", WORKFLOW, TODO],
        vec![
            "workflow", "status", "set", "--group", "done", "--", WORKFLOW, TODO,
        ],
        vec![
            "workflow", "status", "add", "--group", "todo", "--", WORKFLOW, "lost",
        ],
        vec!["workflow", "delete", "--", WORKFLOW],
        vec![
            "workflow",
            "transition",
            "remove",
            &flagged("from", TODO),
            &flagged("to", TODO),
            "--",
            WORKFLOW,
        ],
        vec![
            "workflow",
            "move-entries",
            &format!("--from={WORKFLOW}:{DOING}"),
            "--to",
            "work:todo",
            "--reason",
            "x",
        ],
        // Checkpoints, friction, instructions, the context check.
        vec!["checkpoint", "show", "c99"],
        vec!["checkpoint", "show"],
        vec!["instructions", "ack", "i1"],
        vec!["instructions", "ack", "i99"],
        vec!["session", "check"],
        vec![
            "friction",
            "settle",
            KEY,
            "--outcome",
            "dismissed",
            "--reason",
            "x",
        ],
        vec!["friction", "add", "error", "--key", KEY],
        vec!["friction", "add", "tool-gap", "--key", KEY],
        vec!["friction", "add", "error", "--key", "text"],
        vec!["retro"],
        vec!["fog", "dismiss", "f1", "--reason", "x"],
        vec![
            "log",
            "add",
            "I'll come back to it.",
            "--follow-up",
            "Later",
            "--follow-up-next",
            "x",
            "--follow-up-by",
            "agent",
            &flagged("follow-up-workflow", WORKFLOW),
            &flagged("follow-up-status", REVIEW),
        ],
    ] {
        walk.act(&args);
    }
    let kind = &["--", OTHER];
    walk.see(&[&["session", "reopen", "--reason", "x"], &kind[..]].concat());
    let other = &flagged("session", OTHER);
    walk.see(&[other, "entry", "edit", "e1", "--append", "x"]);
    walk.see(&[
        other,
        "friction",
        "settle",
        KEY,
        "--outcome",
        "filed",
        "--link",
        "x",
    ]);
    walk.see(&[other, "fog", "dismiss", "f2", "--reason", "x"]);
    // An open checkpoint.
    walk.act(&["checkpoint", "run"]);
    walk.act(&["checkpoint", "show"]);
    walk.act(&["log", "add", "Held."]);
    walk.act(&["log", "add", "Held again."]);
    walk.act(&["checkpoint", "settle", "c1.1", "c2.1", "--outcome", "none"]);
    walk.act(&[
        "checkpoint",
        "settle",
        "c2.1",
        "c2.2",
        "--outcome",
        "recorded",
    ]);
    let shown = walk.env.json(&[ACTING, "checkpoint", "show"]);
    let items = shown["data"]["checkpoint"]["items"].as_array().unwrap();
    let friction = items.iter().find(|item| item["kind"] == "friction");
    walk.act(&[
        "checkpoint",
        "settle",
        friction.unwrap()["id"].as_str().unwrap(),
        "--outcome",
        "recorded",
        "--friction-kind",
        "error",
        "--friction-key",
        "text",
    ]);
    walk.see(&["session", "resume", "--", SESSION]);
    walk.see(&["session", "close", "--", SESSION]);
    settle_everything(&walk.env);
    // Friction that holds the session.
    for _ in 0..3 {
        walk.act(&["friction", "add", "error", "--key", KEY]);
    }
    walk.act(&[
        "friction",
        "settle",
        KEY,
        "--outcome",
        "filed",
        "--link",
        "x",
    ]);
    walk.act(&["log", "add", "Held."]);
    walk.see(&["friction", "list", "--pending"]);
    walk.see(&["session", "show", "--", SESSION]);
    walk.env
        .sql("UPDATE friction_keys SET pending_session_id = NULL");
    // Instructions that hold it.
    walk.ok(&[
        "instructions",
        "add",
        "Say it.",
        "--layer",
        "global",
        "--cadence",
        "every:1",
    ]);
    walk.act(&["log", "add", "One."]);
    walk.act(&["log", "add", "Held."]);
    walk.act(&["log", "add", "Held again."]);
    walk.act(&["checkpoint", "run"]);
    walk.act(&["friction", "add", "tool-gap", "--key", "x"]);
    walk.see(&["session", "close", "--", SESSION]);
    walk.env.sql("UPDATE instructions SET removed_at = '2026-01-01T00:00:00Z', removed_reason = 'x' WHERE cadence = 'every:1'; DELETE FROM pending_instructions;");
    // The other holds.
    walk.env.sql("UPDATE sessions SET write_count = write_count + 100000; UPDATE workspaces SET context_check_every = 1");
    walk.act(&["log", "add", "Held."]);
    walk.act(&["log", "add", "Held again."]);
    walk.act(&["session", "check", "--have-all"]);
    walk.env.relax_context_check();
    support::finished_entries(&walk.env, SESSION, 200);
    walk.act(&["checkpoint", "run"]);
    walk.act(&["log", "add", "Held."]);
    walk.act(&["log", "add", "Held again."]);
    settle_everything(&walk.env);
    walk.env
        .sql("UPDATE entries SET deleted_at = '2026-01-01T00:00:00Z' WHERE number > 10");
    walk.env.sql("UPDATE entries SET updated_at = '2026-01-01T00:00:00Z', checked_at = '2026-01-01T00:00:00Z' WHERE number = 1");
    walk.act(&["log", "add", "Held."]);
    walk.act(&["log", "add", "Held again."]);
    walk.see(&["entry", "list", "--overdue"]);
    // Every session is stale.
    walk.env.sql("UPDATE sessions SET last_activity_at = '2026-01-01T00:00:00Z', created_at = '2026-01-01T00:00:00Z'");
    walk.see(&["session", "start", "new", "--harness", "codex"]);
    walk.done()
}

/// Meets what this machine says of the work of [`MACHINE`], which made the
/// workspace `repo` of the same repository, first from the checkout, which
/// has no workspace here, then from outside any repository.
fn walk_another_machines_work() -> Walked {
    let service = SyncService::start();
    let theirs = working(&service, MACHINE, Some(ORIGIN));
    theirs.ok(&[
        "instructions",
        "add",
        "Say it.",
        "--layer",
        "global",
        "--cadence",
        "start",
    ]);
    theirs.ok(&["machine", "add", "--reason", "x", "--", BUILD_BOX]);
    theirs.ok(&["sync", "now"]);
    let env = checkout(&service, "pc", Some(ORIGIN));
    env.ok(&["sync", "now"]);
    let instruction = env.json(&["instructions", "list", "--all-machines"]);
    let global = &instruction["data"]["other_machines"][0]["instructions"]["global"];
    let id = global[0]["id"].as_str().unwrap().to_owned();
    // What a command run on a copy of the data sends must not reach it.
    drop(service);
    let checkout = env.repo.clone();
    let outside = env.outside();
    let mut walk = Walk::of(env, checkout.clone());
    walk.see(&["entry", "list"]);
    walk.dir = outside;
    walk.see(&["entry", "list", "--workspace", "repo"]);
    walk.see(&["session", "show", "--workspace", "repo", "s1"]);
    let machine = &flagged("machine", MACHINE);
    walk.see(&["waiting", "--workspace", "repo", machine]);
    walk.see(&["entry", "show", "e1", "--workspace", "repo", machine]);
    walk.see(&[
        "instructions",
        "edit",
        &id,
        &flagged("text", "- Say $(: > ran) `x`."),
    ]);
    walk.see(&["instructions", "edit", &id, machine]);
    walk.see(&[
        "instructions",
        "remove",
        &id,
        &flagged("reason", "-x; : > ran"),
    ]);
    walk.see(&["machine", "add", "--reason", "x", "--", BUILD_BOX]);
    walk.see(&["sync", "status"]);
    walk.dir = checkout;
    walk.see(&["init"]);
    walk.see(&["workspace", "link", "repo", "--reason", "x"]);
    walk.see(&["workspace", "link", "repo", machine, "--reason", "x"]);
    walk.done()
}

/// `--<name>=<value>`, one argument whatever `value` starts with.
fn flagged(name: &str, value: &str) -> String {
    format!("--{name}={value}")
}

/// A workspace `repo` with the workflow [`WORKFLOW`], the session
/// `-Release 0.9` with e1 in [`TODO`], e2 of `work` blocked by e1, e4 with
/// no next step, e5 finished, and e6 of a deleted session, and the closed
/// session [`OTHER`], which finished e3.
fn named_awkwardly() -> Env {
    let mut env = Env::new();
    env.settle_first_checkpoints = false;
    env.ok(&["init"]);
    env.fill_next_steps = false;
    for name in [SESSION, OTHER, DELETED] {
        env.ok(&["session", "start", "--harness", "claude-code", "--", name]);
        env.settle_first_checkpoint(name);
        acknowledge(&env, name);
    }
    env.relax_context_check();
    let acting = |args: &[&str]| env.ok(&[&[ACTING], args].concat());
    acting(&["workflow", "create", "--", WORKFLOW]);
    for (status, group, mark) in [
        (DONE, "done", None),
        ("done", "done", None),
        (TODO, "todo", None),
        ("doing", "in_progress", None),
        (DOING, "in_progress", Some("--requires-reason")),
        (REVIEW, "waiting", Some("--needs-human")),
    ] {
        let mut args = vec!["workflow", "status", "add", "--group", group];
        args.extend(mark);
        if group != "done" {
            args.extend(["--check-within", "30d"]);
        }
        args.extend(["--", WORKFLOW, status]);
        if group != "done" && status == TODO {
            acting(&[
                "workflow",
                "transition",
                "add",
                "--from",
                "any",
                &flagged("to", DONE),
                "--",
                WORKFLOW,
            ]);
        }
        acting(&args);
    }
    for (from, to) in [
        (TODO, DOING),
        (DOING, REVIEW),
        (TODO, "doing"),
        ("doing", "done"),
    ] {
        acting(&[
            "workflow",
            "transition",
            "add",
            &flagged("from", from),
            &flagged("to", to),
            "--",
            WORKFLOW,
        ]);
    }
    let next = ["--next-step", "Carry on.", "--next-by", "agent"];
    let in_todo = [&flagged("workflow", WORKFLOW)[..], &flagged("status", TODO)];
    acting(&[&["entry", "add", "Ship it"][..], &in_todo, &next].concat());
    acting(
        &[
            &[
                "entry",
                "add",
                "After it",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--blocked-by",
                "e1",
            ][..],
            &next,
        ]
        .concat(),
    );
    let other = &flagged("session", OTHER);
    env.ok(&[&[other, "entry", "add", "Theirs"][..], &in_todo, &next].concat());
    acting(&[&["entry", "add", "No next step"][..], &in_todo, &next].concat());
    acting(&[&["entry", "add", "Finished"][..], &in_todo, &next].concat());
    acting(&["entry", "status", "e5", "--", DONE]);
    let gone = &flagged("session", DELETED);
    env.ok(&[
        &[gone, "entry", "add", "Deleted with its session"][..],
        &in_todo,
        &next,
    ]
    .concat());
    env.ok(&[gone, "entry", "status", "e6", "--", DONE]);
    acting(&["fog", "add", "Does it scale?"]);
    env.ok(&[other, "fog", "add", "Theirs?"]);
    env.ok(&[other, "fog", "dismiss", "f2", "--reason", "x"]);
    env.ok(&[other, "entry", "status", "e3", "--", DONE]);
    for name in [OTHER, DELETED] {
        env.run(&["session", "close", "--", name]);
        acknowledge(&env, name);
        env.ok(&["session", "close", "--", name]);
    }
    env.ok(&[
        "session",
        "delete",
        "--reason",
        "x",
        "--user-said",
        "Yes.",
        "--",
        DELETED,
    ]);
    env.sql("UPDATE entries SET next_step = NULL, next_by = NULL WHERE number = 4");
    env
}

/// [`Env::ack_pending`] for a session whose name may start with `-`.
fn acknowledge(env: &Env, session: &str) {
    let session = &flagged("session", session);
    let listed = env.json(&[session, "instructions", "pending"]);
    for pending in listed["data"]["pending_instructions"].as_array().unwrap() {
        let id = pending["id"].as_str().unwrap();
        env.ok(&[session, "instructions", "ack", id]);
    }
}

/// Marks every item of every checkpoint settled, whatever it asks.
fn settle_everything(env: &Env) {
    env.sql(
        "UPDATE checkpoint_items SET outcome = 'none', settled_at = '2026-01-01T00:00:00Z' WHERE settled_at IS NULL;
         UPDATE checkpoints SET settled_at = '2026-01-01T00:00:00Z' WHERE settled_at IS NULL;",
    );
}

/// The code `command` is refused with, or nothing, run by a shell where
/// `orcnotes` is the built CLI, on a copy of `env`'s data.
fn run_on_a_copy(env: &Env, dir: &Path, command: &str) -> String {
    let copy = tempfile::tempdir().unwrap();
    copy_folder(&env.data, copy.path());
    // After `--`, a session's placeholder stands for one that starts with `-`.
    let command = command
        .replace("<name>...", "<name>")
        .replace("-- <name>", &format!("-- {}", shell_word(SESSION)));
    let output = std::process::Command::new("/bin/sh")
        .args(["-c", &filled(&command, placeholder)])
        .current_dir(dir)
        .env_clear()
        .env("HOME", env.home())
        .env("CLAUDE_CONFIG_DIR", &env.claude)
        .env("PATH", &env.bin)
        .env("ORCNOTES_DATA_DIR", copy.path())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!dir.join("ran").exists(), "ran: {command}");
    stderr
        .lines()
        .find_map(|line| line.strip_prefix("REFUSED "))
        .and_then(|line| line.split(':').next())
        .unwrap_or_default()
        .to_owned()
}

/// Copies what the folder `from` holds into `to`, but the locks.
fn copy_folder(from: &Path, to: &Path) {
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let into = to.join(entry.file_name());
        if entry.path().is_dir() {
            std::fs::create_dir(&into).unwrap();
            copy_folder(&entry.path(), &into);
        } else if entry.path().extension().is_none_or(|kind| kind != "lock") {
            std::fs::copy(entry.path(), into).unwrap();
        }
    }
}
