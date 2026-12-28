//! Every CLI write on a connected machine records its operation in the
//! outbox, in its own transaction, not yet sent (sync-service FR-015,
//! AC-014); nothing machine-local enters the outbox (FR-022); and a machine
//! that isn't connected records nothing (NFR-002).

mod support;

use orcnotes_core::Store;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use support::sync_service::SyncService;
use support::{Env, noted, noted_json};

fn ok(env: &Env, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let run = env.run(&all);
    assert_eq!(
        run.code, 0,
        "orcnotes {all:?} failed: {}{}",
        run.stdout, run.stderr
    );
    run.json()
}

fn outbox(env: &Env) -> Vec<Value> {
    let mut store = Store::open(&env.data).unwrap();
    store
        .read(orcnotes::operations::outbox)
        .unwrap()
        .iter()
        .map(|envelope| serde_json::to_value(envelope).unwrap())
        .collect()
}

/// Makes the session `name` stale: idle for 15 days.
fn age(env: &Env, name: &str) {
    env.sql(&format!(
        "UPDATE sessions SET last_activity_at = '{}' WHERE name = '{name}'",
        orcnotes_core::clock::seconds_ago(15 * 86_400)
    ));
}

fn last(env: &Env) -> Value {
    outbox(env).pop().expect("an operation")
}

/// A connected machine with the workspace, the session `s1` ready to
/// write, and an entry, a question, and a fog item, whose IDs are under
/// `build`, `ask`, and `fog`.
struct Connected {
    _service: SyncService,
    env: Env,
    ids: BTreeMap<&'static str, String>,
}

fn connected() -> Connected {
    let service = SyncService::start();
    let (_, token) = service.add_machine("mac");
    let mut env = Env::new();
    env.settle_first_checkpoints = false;
    env.fill_next_steps = false;
    ok(
        &env,
        &["sync", "connect", &service.url(), "--token", &token],
    );
    ok(&env, &["init"]);
    let started = ok(
        &env,
        &["session", "start", "s1", "--harness", "claude-code"],
    );
    let start = started["instructions"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(&env, &["--session", "s1", "instructions", "ack", &start]);
    ok(&env, &["--session", "s1", "checkpoint", "run"]);
    ok(
        &env,
        &[
            "--session",
            "s1",
            "checkpoint",
            "settle",
            "c1.1",
            "--outcome",
            "none",
        ],
    );
    let id = |value: Value, key: &str| value["data"][key]["id"].as_str().unwrap().to_owned();
    let build = id(
        ok(
            &env,
            &[
                "--session",
                "s1",
                "entry",
                "add",
                "Build",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--next-step",
                "Start.",
                "--next-by",
                "agent",
            ],
        ),
        "entry",
    );
    let ask = id(
        ok(
            &env,
            &[
                "--session",
                "s1",
                "entry",
                "add",
                "Ask",
                "--workflow",
                "question",
                "--status",
                "open",
                "--next-step",
                "Ask.",
                "--next-by",
                "agent",
            ],
        ),
        "entry",
    );
    let fog = id(
        ok(&env, &["--session", "s1", "fog", "add", "Unclear"]),
        "fog_item",
    );
    let mut ids = BTreeMap::new();
    ids.insert("build", build);
    ids.insert("ask", ask);
    ids.insert("fog", fog);
    ids.insert("start", start);
    Connected {
        _service: service,
        env,
        ids,
    }
}

/// Opens a checkpoint of s1 with `checkpoint run` and returns the ID of its
/// friction item.
fn open_friction_item(connected: &Connected) -> String {
    let opened = connected.run(&["--session", "s1", "checkpoint", "run"]);
    opened["data"]["checkpoint"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["kind"] == "friction")
        .and_then(|item| item["id"].as_str())
        .expect("a friction item")
        .to_owned()
}

impl Connected {
    /// `words` with each `{name}` replaced by the ID under it.
    fn words(&self, words: &[&str]) -> Vec<String> {
        words
            .iter()
            .map(|word| {
                let mut word = (*word).to_owned();
                for (name, id) in &self.ids {
                    word = word.replace(&format!("{{{name}}}"), id);
                }
                word
            })
            .collect()
    }

    fn run(&self, words: &[&str]) -> Value {
        let words = self.words(words);
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        ok(&self.env, &words)
    }

    /// Starts the session `s2` and acknowledges its start instructions.
    fn start_s2(&self) {
        let started = self.run(&["session", "start", "s2", "--harness", "codex"]);
        for pending in started["instructions"].as_array().unwrap() {
            self.run(&[
                "--session",
                "s2",
                "instructions",
                "ack",
                pending["id"].as_str().unwrap(),
            ]);
        }
    }

    /// Closes `s2` as an agent does: a close refused over its close
    /// instructions, each acknowledged, then the close.
    fn close_s2(&self) {
        let refused = self.env.json(&["session", "close", "s2"]);
        if refused["ok"] == true {
            return;
        }
        for instruction in refused["error"]["details"]["instructions"]
            .as_array()
            .unwrap()
        {
            self.run(&[
                "--session",
                "s2",
                "instructions",
                "ack",
                instruction["id"].as_str().unwrap(),
            ]);
        }
        self.run(&["session", "close", "s2"]);
    }
}

/// A test that `words`, run after `before` on a connected machine, records
/// exactly one operation, of `kind`.
macro_rules! records {
    ($name:ident, $kind:literal, [$($before:expr),* $(,)?], $words:expr) => {
        #[test]
        fn $name() {
            let connected = connected();
            $(connected.run(&$before);)*
            let before = outbox(&connected.env).len();
            connected.run(&$words);
            let after = outbox(&connected.env);
            assert_eq!(
                (after.len() - before, after.last().unwrap()["kind"].as_str()),
                (1, Some($kind))
            );
        }
    };
}

mod given_a_connected_machine {
    use super::*;

    const S1: &str = "--session";

    #[test]
    fn when_a_workspace_is_initialised_then_it_records_it() {
        let connected = connected();
        let outside = connected.env.outside();
        let before = outbox(&connected.env).len();

        connected
            .env
            .run_with(&outside, &["init", "--workspace", "other", "--empty"], &[]);

        // Its location follows it (workspace-locations FR-003), so the
        // command's own operation is the first it records.
        assert_eq!(outbox(&connected.env)[before]["kind"], "workspace.create");
    }
    records!(
        when_a_session_starts_then_it_records_it,
        "session.start",
        [],
        ["session", "start", "s2", "--harness", "codex"]
    );
    records!(
        when_a_session_resumes_then_it_records_it,
        "session.resume",
        [],
        ["session", "resume", "s1", "--harness", "claude-code"]
    );
    records!(
        when_a_context_check_is_answered_then_it_records_it,
        "session.check",
        [],
        [S1, "s1", "session", "check", "--reload"]
    );
    #[test]
    fn when_a_session_closes_then_it_records_it() {
        let connected = connected();
        connected.start_s2();

        connected.close_s2();

        assert_eq!(last(&connected.env)["kind"], "session.close");
    }

    #[test]
    fn when_a_session_is_kept_under_a_rule_then_it_records_it() {
        let connected = connected();
        connected.run(&[S1, "s1", "workspace", "set", "--idle-after", "3d"]);
        connected.start_s2();
        connected.env.sql(&format!(
            "UPDATE sessions SET last_activity_at = '{}' WHERE name = 's2'",
            orcnotes_core::clock::seconds_ago(4 * 86_400)
        ));

        connected.run(&["session", "keep", "s2", "--reason", "In use."]);

        assert_eq!(last(&connected.env)["kind"], "session.keep");
    }

    /// Older machines have no default, so they would find it isn't stale and
    /// stop their copies (review round 1 of #373, H1).
    #[test]
    fn when_a_session_is_kept_without_a_rule_then_it_records_nothing() {
        let connected = connected();
        connected.start_s2();
        age(&connected.env, "s2");
        let before = outbox(&connected.env).len();

        connected.run(&["session", "keep", "s2", "--reason", "In use."]);

        assert_eq!(outbox(&connected.env).len(), before);
    }

    #[test]
    fn when_several_are_kept_without_a_rule_then_it_records_nothing() {
        let connected = connected();
        connected.start_s2();
        connected.run(&["session", "start", "s3", "--harness", "claude-code"]);
        for name in ["s2", "s3"] {
            age(&connected.env, name);
        }
        let before = outbox(&connected.env).len();

        connected.run(&["session", "keep", "s2", "s3", "--reason", "In use."]);

        assert_eq!(outbox(&connected.env).len(), before);
    }

    /// Older machines refuse to keep a closed session, so none is asked to.
    #[test]
    fn when_a_closed_session_is_kept_then_it_records_nothing() {
        let connected = connected();
        connected.start_s2();
        connected.close_s2();
        age(&connected.env, "s2");
        let before = outbox(&connected.env).len();

        connected.run(&["session", "keep", "s2", "--reason", "For the audit."]);

        assert_eq!(outbox(&connected.env).len(), before);
    }

    #[test]
    fn when_open_and_closed_sessions_are_kept_together_under_a_rule_then_it_records_the_open_ones_alone()
     {
        let connected = connected();
        connected.run(&[S1, "s1", "workspace", "set", "--idle-after", "3d"]);
        connected.start_s2();
        for name in ["s3", "s4"] {
            connected.run(&["session", "start", name, "--harness", "claude-code"]);
        }
        connected.close_s2();
        for name in ["s2", "s3", "s4"] {
            age(&connected.env, name);
        }
        let before = outbox(&connected.env).len();

        connected.run(&["session", "keep", "s3", "s2", "s4", "--reason", "In use."]);

        let kept: Vec<Value> = outbox(&connected.env)[before..]
            .iter()
            .map(|op| json!([op["kind"], op["body"]["target"]["was"]]))
            .collect();
        assert_eq!(
            kept,
            [json!(["session.keep", "s3"]), json!(["session.keep", "s4"])]
        );
    }

    records!(
        when_a_workspace_setting_changes_then_it_records_it,
        "workspace.set",
        [],
        [
            S1,
            "s1",
            "workspace",
            "set",
            "--drift-after",
            "4",
            "--user-said",
            "Four."
        ]
    );
    records!(
        when_an_instruction_is_added_then_it_records_it,
        "instructions.add",
        [],
        [
            S1,
            "s1",
            "instructions",
            "add",
            "Check.",
            "--layer",
            "workspace",
            "--cadence",
            "every:9"
        ]
    );
    records!(
        when_an_instruction_is_acknowledged_then_it_records_it,
        "instructions.ack",
        [["session", "resume", "s1", "--harness", "claude-code"]],
        [S1, "s1", "instructions", "ack", "{start}"]
    );
    records!(
        when_a_workflow_is_created_then_it_records_it,
        "workflow.create",
        [],
        [S1, "s1", "workflow", "create", "review"]
    );
    records!(
        when_a_workflow_is_renamed_then_it_records_it,
        "workflow.rename",
        [],
        [S1, "s1", "workflow", "rename", "check", "checks"]
    );
    records!(
        when_a_status_is_added_then_it_records_it,
        "workflow.status.add",
        [],
        [
            S1,
            "s1",
            "workflow",
            "status",
            "add",
            "work",
            "review",
            "--group",
            "in_progress"
        ]
    );
    records!(
        when_a_status_is_renamed_then_it_records_it,
        "workflow.status.rename",
        [],
        [
            S1, "s1", "workflow", "status", "rename", "work", "waiting", "blocked"
        ]
    );
    records!(
        when_a_status_is_set_then_it_records_it,
        "workflow.status.set",
        [],
        [
            S1,
            "s1",
            "workflow",
            "status",
            "set",
            "work",
            "doing",
            "--position",
            "1"
        ]
    );
    records!(
        when_a_transition_is_added_then_it_records_it,
        "workflow.transition.add",
        [],
        [
            S1,
            "s1",
            "workflow",
            "transition",
            "add",
            "work",
            "--from",
            "todo",
            "--to",
            "waiting"
        ]
    );
    records!(
        when_a_transition_is_removed_then_it_records_it,
        "workflow.transition.remove",
        [],
        [
            S1,
            "s1",
            "workflow",
            "transition",
            "remove",
            "work",
            "--from",
            "doing",
            "--to",
            "waiting"
        ]
    );
    records!(
        when_an_entry_is_added_then_it_records_it,
        "entry.add",
        [],
        [
            S1,
            "s1",
            "entry",
            "add",
            "More",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--next-step",
            "Go.",
            "--next-by",
            "agent"
        ]
    );
    records!(
        when_an_entry_is_edited_then_it_records_it,
        "entry.edit",
        [],
        [S1, "s1", "entry", "edit", "{build}", "--title", "Build it"]
    );
    records!(
        when_an_entry_moves_status_then_it_records_it,
        "entry.status",
        [],
        [
            S1,
            "s1",
            "entry",
            "status",
            "{build}",
            "doing",
            "--next-step",
            "Go.",
            "--next-by",
            "agent"
        ]
    );
    records!(
        when_an_entry_moves_workflow_then_it_records_it,
        "entry.workflow",
        [],
        [
            S1,
            "s1",
            "entry",
            "workflow",
            "{build}",
            "check",
            "--status",
            "todo",
            "--next-step",
            "Check.",
            "--next-by",
            "agent"
        ]
    );
    records!(
        when_an_entry_gets_a_next_step_then_it_records_it,
        "entry.next",
        [],
        [
            S1,
            "s1",
            "entry",
            "next",
            "{build}",
            "--next-step",
            "Plan.",
            "--next-by",
            "agent"
        ]
    );
    records!(
        when_an_entry_is_touched_then_it_records_it,
        "entry.touch",
        [],
        [
            S1,
            "s1",
            "entry",
            "touch",
            "{build}",
            "--note",
            "Still on it."
        ]
    );
    records!(
        when_an_entry_is_reopened_then_it_records_it,
        "entry.reopen",
        [[
            S1, "s1", "entry", "status", "{build}", "dropped", "--reason", "Not now."
        ]],
        [
            S1,
            "s1",
            "entry",
            "reopen",
            "{build}",
            "--reason",
            "Needed after all.",
            "--next-step",
            "Pick it up.",
            "--next-by",
            "agent"
        ]
    );
    #[test]
    fn when_the_context_check_thresholds_are_set_then_its_operation_is_body_version_2_with_them() {
        let connected = connected();
        connected.run(&[
            S1,
            "s1",
            "workspace",
            "set",
            "--context-check-every",
            "80",
            "--context-check-after",
            "2h",
            "--user-said",
            "Every 80 writes or two hours.",
        ]);
        let operation = last(&connected.env);
        assert_eq!(
            (
                operation["kind"].clone(),
                operation["body"]["v"].clone(),
                operation["body"]["context_check_every"].clone(),
                operation["body"]["context_check_after"].clone()
            ),
            (
                serde_json::json!("workspace.set"),
                serde_json::json!(2),
                serde_json::json!("80"),
                serde_json::json!("2h")
            )
        );
    }
    #[test]
    fn when_a_line_gives_its_entry_a_next_step_then_its_operation_is_body_version_2_with_it() {
        let connected = connected();
        connected.run(&[
            S1,
            "s1",
            "log",
            "add",
            "On build.",
            "--entry",
            "{build}",
            "--next-step",
            "Ship it.",
            "--next-by",
            "agent",
        ]);
        let operation = last(&connected.env);
        assert_eq!(
            (
                operation["kind"].clone(),
                operation["body"]["v"].clone(),
                operation["body"]["next"]["next_step"]["text"].clone(),
                operation["body"]["next"]["next_step"]["by"].clone()
            ),
            (
                serde_json::json!("log.add"),
                serde_json::json!(2),
                serde_json::json!("Ship it."),
                serde_json::json!("agent")
            )
        );
    }

    // Review round 1 of #222, M1: the step's machine rides in the body.
    #[test]
    fn when_a_line_gives_its_entry_a_next_step_on_a_machine_then_its_operation_names_the_machine() {
        let connected = connected();
        connected.run(&["machine", "add", "buildbox", "--reason", "The build box."]);
        connected.run(&[
            S1,
            "s1",
            "log",
            "add",
            "On build, on the box.",
            "--entry",
            "{build}",
            "--next-step",
            "Ship it.",
            "--next-by",
            "agent",
            "--runs-on",
            "buildbox",
        ]);
        let operation = last(&connected.env);
        assert_eq!(
            operation["body"]["next"]["next_step"]["runs_on"]["was"], "buildbox",
            "{operation}"
        );
    }

    #[test]
    fn when_a_line_declares_no_promise_then_its_operation_is_body_version_3_with_it() {
        let connected = connected();
        connected.run(&[S1, "s1", "log", "add", "Read the logs.", "--no-promise"]);
        let operation = last(&connected.env);
        assert_eq!(
            (
                operation["kind"].clone(),
                operation["body"]["v"].clone(),
                operation["body"]["no_promise"].clone()
            ),
            (
                serde_json::json!("log.add"),
                serde_json::json!(3),
                serde_json::json!(true)
            )
        );
    }

    #[test]
    fn when_a_line_declares_no_promise_and_gives_a_next_step_then_its_operation_is_body_version_3_with_both()
     {
        let connected = connected();
        connected.run(&[
            S1,
            "s1",
            "log",
            "add",
            "On build.",
            "--no-promise",
            "--entry",
            "{build}",
            "--next-step",
            "Ship it.",
            "--next-by",
            "agent",
        ]);
        let operation = last(&connected.env);
        assert_eq!(
            (
                operation["body"]["v"].clone(),
                operation["body"]["no_promise"].clone(),
                operation["body"]["next"]["next_step"]["text"].clone()
            ),
            (
                serde_json::json!(3),
                serde_json::json!(true),
                serde_json::json!("Ship it.")
            )
        );
    }

    #[test]
    fn when_a_line_gives_a_next_step_without_declaring_then_its_operation_has_no_no_promise() {
        let connected = connected();
        connected.run(&[
            S1,
            "s1",
            "log",
            "add",
            "On build.",
            "--entry",
            "{build}",
            "--next-step",
            "Ship it.",
            "--next-by",
            "agent",
        ]);
        let operation = last(&connected.env);
        assert_eq!(operation["body"].get("no_promise").cloned(), None);
    }

    #[test]
    fn when_a_line_gives_no_next_step_then_its_operation_stays_body_version_1() {
        let connected = connected();
        connected.run(&[S1, "s1", "log", "add", "Plain.", "--entry", "{build}"]);
        let operation = last(&connected.env);
        assert_eq!(
            (
                operation["body"]["v"].clone(),
                operation["body"].get("next").cloned()
            ),
            (serde_json::json!(1), None)
        );
    }

    #[test]
    fn when_a_friction_item_is_settled_recording_friction_then_its_operation_is_body_version_2_with_it()
     {
        let connected = connected();
        let item = open_friction_item(&connected);
        connected.run(&[
            S1,
            "s1",
            "checkpoint",
            "settle",
            &item,
            "--outcome",
            "recorded",
            "--friction-kind",
            "shell",
            "--friction-key",
            "shell:quote",
            "--friction-note",
            "Quoted a backtick.",
        ]);
        let operation = last(&connected.env);
        assert_eq!(
            (
                operation["kind"].clone(),
                operation["body"]["v"].clone(),
                operation["body"]["friction"].clone()
            ),
            (
                serde_json::json!("checkpoint.settle"),
                serde_json::json!(2),
                serde_json::json!([{
                    "friction_kind": "shell",
                    "key": "shell:quote",
                    "note": "Quoted a backtick."
                }])
            )
        );
    }

    #[test]
    fn when_a_friction_item_is_settled_without_friction_then_its_operation_stays_body_version_1() {
        let connected = connected();
        let item = open_friction_item(&connected);
        connected.run(&[S1, "s1", "checkpoint", "settle", &item, "--outcome", "none"]);
        let operation = last(&connected.env);
        assert_eq!(
            (
                operation["body"]["v"].clone(),
                operation["body"].get("friction").cloned()
            ),
            (serde_json::json!(1), None)
        );
    }

    #[test]
    fn when_an_entry_is_parked_with_a_reason_then_its_operation_is_body_version_3_with_both() {
        let connected = connected();
        connected.run(&[
            S1,
            "s1",
            "entry",
            "next",
            "{build}",
            "--next-step",
            "Wait.",
            "--next-by",
            "agent",
            "--revisit",
            "3d",
            "--reason",
            "Waits on the account.",
        ]);
        let operation = last(&connected.env);
        assert_eq!(
            (
                operation["body"]["v"].clone(),
                operation["body"]["revisit"].clone(),
                operation["body"]["reason"].clone()
            ),
            (
                serde_json::json!(3),
                serde_json::json!("3d"),
                serde_json::json!("Waits on the account.")
            )
        );
    }

    /// Adds an entry in `work`/`needs-human` with a note and its step the
    /// human's, returning its ID.
    fn needs_human(connected: &Connected) -> String {
        let added = connected.run(&[
            S1,
            "s1",
            "entry",
            "add",
            "Wait",
            "--workflow",
            "work",
            "--status",
            "needs-human",
            "--human-note",
            &noted("Please decide."),
            "--next-step",
            "Decide.",
            "--next-by",
            "human",
        ]);
        added["data"]["entry"]["id"].as_str().unwrap().to_owned()
    }

    #[test]
    fn when_text_is_appended_keeping_the_human_note_then_its_operation_is_body_version_2_with_it() {
        let connected = connected();
        let id = needs_human(&connected);
        connected.run(&[
            S1,
            "s1",
            "entry",
            "edit",
            &id,
            "--append",
            "Asked again.",
            "--human-note-unchanged",
        ]);
        let operation = last(&connected.env);
        assert_eq!(
            (
                operation["kind"].clone(),
                operation["body"]["v"].clone(),
                operation["body"]["human_note_unchanged"].clone()
            ),
            (
                serde_json::json!("entry.edit"),
                serde_json::json!(2),
                serde_json::json!(true)
            )
        );
    }

    #[test]
    fn when_an_entry_is_edited_without_keeping_the_note_then_its_operation_stays_body_version_1() {
        let connected = connected();
        connected.run(&[S1, "s1", "entry", "edit", "{build}", "--append", "More."]);
        let operation = last(&connected.env);
        assert_eq!(
            (
                operation["body"]["v"].clone(),
                operation["body"].get("human_note_unchanged").cloned()
            ),
            (serde_json::json!(1), None)
        );
    }

    #[test]
    fn when_a_next_step_is_confirmed_then_its_operation_is_body_version_4_with_the_note() {
        let connected = connected();
        connected.run(&[S1, "s1", "log", "add", "On build.", "--entry", "{build}"]);
        connected.run(&[
            S1,
            "s1",
            "entry",
            "next",
            "{build}",
            "--still-current",
            "--note",
            "Still waiting.",
        ]);
        let operation = last(&connected.env);
        assert_eq!(
            (
                operation["kind"].clone(),
                operation["body"]["v"].clone(),
                operation["body"]["still_current"]["note"].clone(),
                operation["body"].get("next_step").cloned()
            ),
            (
                serde_json::json!("entry.next"),
                serde_json::json!(4),
                serde_json::json!("Still waiting."),
                None
            )
        );
    }

    // What releases to 0.11.0 read, so none of their copies stops at it
    // (agent-paper-cuts AC-006).
    #[test]
    fn when_a_finished_blocker_is_settled_as_still_current_then_its_operation_keeps_the_form_0_11_0_reads()
     {
        let connected = connected();
        connected.run(&[
            S1,
            "s1",
            "entry",
            "link",
            "{build}",
            "--blocked-by",
            "{ask}",
        ]);
        connected.run(&[
            S1, "s1", "entry", "status", "{ask}", "answered", "--reason", "Yes.",
        ]);
        connected.run(&[S1, "s1", "checkpoint", "run"]);
        let raised = &last(&connected.env)["body"]["effects"]["checkpoints"][0]["items"];
        let finished = raised.as_array().unwrap().iter();
        let number = finished
            .filter(|item| item["kind"] == "blocker_finished")
            .map(|item| item["number"].to_string())
            .next()
            .unwrap();
        connected.run(&[
            S1,
            "s1",
            "checkpoint",
            "settle",
            &format!("c2.{number}"),
            "--outcome",
            "still-current",
            "--note",
            "Held.",
        ]);
        let mut body = last(&connected.env)["body"].clone();
        for shared in ["session", "carry_out", "new", "writer", "expect", "effects"] {
            body.as_object_mut().unwrap().remove(shared);
        }
        assert_eq!(
            body,
            serde_json::json!({
                "v": 1,
                "items": [format!("c2.{number}")],
                "outcome": "still-current",
                "note": "Held.",
                "follow_ups": {
                    "titles": [],
                    "next_steps": [],
                    "next_bys": [],
                    "runs_on": [],
                    "workflow": null,
                    "status": null
                }
            })
        );
    }

    #[test]
    fn when_a_next_step_is_changed_then_its_operation_stays_body_version_2_without_still_current() {
        let connected = connected();
        connected.run(&[
            S1,
            "s1",
            "entry",
            "next",
            "{build}",
            "--next-step",
            "Ship it.",
            "--next-by",
            "agent",
        ]);
        let operation = last(&connected.env);
        assert_eq!(
            (
                operation["body"]["v"].clone(),
                operation["body"].get("still_current").cloned()
            ),
            (serde_json::json!(2), None)
        );
    }

    #[test]
    fn when_an_entry_is_parked_until_another_finishes_then_its_operation_names_the_trigger_by_global_id()
     {
        let connected = connected();
        connected.run(&[
            S1,
            "s1",
            "entry",
            "next",
            "{build}",
            "--next-step",
            "Wait.",
            "--next-by",
            "agent",
            "--wake-on",
            "{ask}",
            "--reason",
            "Waits on the answer.",
        ]);
        let operation = last(&connected.env);
        assert_eq!(
            (
                operation["body"]["v"].clone(),
                operation["body"]["wake_on"]["was"].clone(),
                operation["body"]["wake_on"]["gid"].is_string()
            ),
            (
                serde_json::json!(3),
                serde_json::json!(connected.ids["ask"]),
                true
            )
        );
    }

    #[test]
    fn when_an_entry_is_parked_until_another_finishes_then_its_operation_names_the_triggers_version_by_the_operation_that_wrote_it()
     {
        let connected = connected();
        let number: i64 = connected.ids["ask"][1..].parse().unwrap();
        let wrote: String = rusqlite::Connection::open(connected.env.data.join("orcnotes.db"))
            .unwrap()
            .query_row(
                "SELECT v.op FROM entry_versions v JOIN entries e ON e.id = v.entry_id
                  WHERE e.number = ?1 ORDER BY v.version DESC LIMIT 1",
                [number],
                |row| row.get(0),
            )
            .unwrap();
        connected.run(&[
            S1,
            "s1",
            "entry",
            "next",
            "{build}",
            "--next-step",
            "Wait.",
            "--next-by",
            "agent",
            "--wake-on",
            "{ask}",
            "--reason",
            "Waits on the answer.",
        ]);
        let operation = last(&connected.env);
        assert_eq!(
            operation["body"]["wake_since"],
            serde_json::json!({"op": wrote})
        );
    }

    #[test]
    fn when_an_entry_is_touched_with_a_revisit_time_only_then_its_operation_stays_body_version_2() {
        let connected = connected();
        connected.run(&[
            S1,
            "s1",
            "entry",
            "touch",
            "{build}",
            "--note",
            "Waits on the account.",
            "--revisit",
            "3d",
        ]);
        let operation = last(&connected.env);
        assert_eq!(
            (
                operation["body"]["v"].clone(),
                operation["body"].get("wake_on").cloned()
            ),
            (serde_json::json!(2), None)
        );
    }

    /// `entry add` in s1 with `extra` after its required flags, and the
    /// operation it recorded.
    fn added_with(extra: &[&str]) -> Value {
        let connected = connected();
        let mut words = vec![
            S1,
            "s1",
            "entry",
            "add",
            "More",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--next-step",
            "Go.",
            "--next-by",
            "agent",
        ];
        words.extend_from_slice(extra);
        connected.run(&words);
        last(&connected.env)
    }

    #[test]
    fn when_an_entry_is_added_without_a_deadline_then_its_operation_stays_body_version_1() {
        let operation = added_with(&[]);

        assert_eq!(
            (
                operation["body"]["v"].clone(),
                operation["body"].get("deadline").cloned()
            ),
            (serde_json::json!(1), None)
        );
    }

    #[test]
    fn when_an_entry_is_added_with_a_deadline_then_its_operation_is_body_version_2_with_it() {
        let operation = added_with(&["--deadline", "3d"]);

        assert_eq!(
            (
                operation["kind"].clone(),
                operation["body"]["v"].clone(),
                operation["body"]["deadline"].clone()
            ),
            (
                serde_json::json!("entry.add"),
                serde_json::json!(2),
                serde_json::json!("3d")
            )
        );
    }

    /// `workspace set` in s1 with `flags` and the user's words, and the
    /// operation it recorded.
    fn set_with(flags: &[&str]) -> Value {
        let connected = connected();
        let mut words = vec![S1, "s1", "workspace", "set"];
        words.extend_from_slice(flags);
        words.extend_from_slice(&["--user-said", "Change the threshold."]);
        connected.run(&words);
        last(&connected.env)
    }

    #[test]
    fn when_the_deadline_warning_is_set_then_its_operation_is_body_version_3_with_it() {
        let operation = set_with(&["--deadline-warning", "1d"]);

        assert_eq!(
            (
                operation["kind"].clone(),
                operation["body"]["v"].clone(),
                operation["body"]["deadline_warning"].clone()
            ),
            (
                serde_json::json!("workspace.set"),
                serde_json::json!(3),
                serde_json::json!("1d")
            )
        );
    }

    #[test]
    fn when_the_deadline_warning_is_cleared_then_its_operation_is_body_version_3_with_it() {
        let connected = connected();
        connected.run(&[
            S1,
            "s1",
            "workspace",
            "set",
            "--deadline-warning",
            "1d",
            "--user-said",
            "A day.",
        ]);
        connected.run(&[
            S1,
            "s1",
            "workspace",
            "set",
            "--clear-deadline-warning",
            "--user-said",
            "Back to the default.",
        ]);
        let operation = last(&connected.env);

        assert_eq!(
            (
                operation["body"]["v"].clone(),
                operation["body"]["clear_deadline_warning"].clone()
            ),
            (serde_json::json!(3), serde_json::json!(true))
        );
    }

    #[test]
    fn when_a_threshold_other_than_the_deadline_warning_is_set_then_its_operation_stays_body_version_2()
     {
        let operation = set_with(&["--drift-after", "5"]);

        assert_eq!(
            (
                operation["body"]["v"].clone(),
                operation["body"].get("deadline_warning").cloned(),
                operation["body"].get("clear_deadline_warning").cloned()
            ),
            (serde_json::json!(2), None, None)
        );
    }

    #[test]
    fn when_a_deadline_is_set_then_its_operation_is_entry_deadline_body_version_1() {
        let connected = connected();
        connected.run(&[S1, "s1", "entry", "deadline", "set", "{build}", "3d"]);
        let operation = last(&connected.env);

        assert_eq!(
            (
                operation["kind"].clone(),
                operation["body"]["v"].clone(),
                operation["body"]["deadline"].clone()
            ),
            (
                serde_json::json!("entry.deadline"),
                serde_json::json!(1),
                serde_json::json!("3d")
            )
        );
    }

    records!(
        when_checklist_items_are_added_then_it_records_it,
        "entry.checklist.add",
        [],
        [
            S1,
            "s1",
            "entry",
            "checklist",
            "add",
            "{build}",
            "Run the tests",
            "Read the log"
        ]
    );
    records!(
        when_a_checklist_item_is_ticked_then_it_records_it,
        "entry.checklist.tick",
        [[
            S1,
            "s1",
            "entry",
            "checklist",
            "add",
            "{build}",
            "Run the tests"
        ]],
        [
            S1,
            "s1",
            "entry",
            "checklist",
            "tick",
            "{build}",
            "1",
            "--evidence",
            "Ran them."
        ]
    );
    records!(
        when_checklist_items_are_waived_then_it_records_it,
        "entry.checklist.waive",
        [[
            S1,
            "s1",
            "entry",
            "checklist",
            "add",
            "{build}",
            "Run the tests"
        ]],
        [
            S1,
            "s1",
            "entry",
            "checklist",
            "waive",
            "{build}",
            "1",
            "--reason",
            "Not needed."
        ]
    );
    records!(
        when_a_retro_is_recorded_then_it_records_it,
        "retro.record",
        [],
        [
            S1,
            "s1",
            "retro",
            "record",
            "--summary",
            "Found the slip.",
            "--entry",
            "{build}",
            "--issue",
            "https://github.com/o/r/issues/1"
        ]
    );
    records!(
        when_an_entry_is_linked_then_it_records_it,
        "entry.link",
        [],
        [
            S1,
            "s1",
            "entry",
            "link",
            "{build}",
            "--related-to",
            "{ask}"
        ]
    );
    records!(
        when_an_entry_is_unlinked_then_it_records_it,
        "entry.unlink",
        [[
            S1,
            "s1",
            "entry",
            "link",
            "{build}",
            "--related-to",
            "{ask}"
        ]],
        [
            S1,
            "s1",
            "entry",
            "unlink",
            "{build}",
            "--related-to",
            "{ask}",
            "--reason",
            "No."
        ]
    );
    records!(
        when_an_entry_is_dropped_and_deleted_then_it_records_the_delete,
        "entry.delete",
        [[
            S1,
            "s1",
            "entry",
            "status",
            "{build}",
            "dropped",
            "--reason",
            "No longer."
        ]],
        [S1, "s1", "entry", "delete", "{build}", "--reason", "Tidy."]
    );
    records!(
        when_an_entry_is_restored_then_it_records_it,
        "entry.restore",
        [
            [
                S1,
                "s1",
                "entry",
                "status",
                "{build}",
                "dropped",
                "--reason",
                "No longer."
            ],
            [S1, "s1", "entry", "delete", "{build}", "--reason", "Tidy."]
        ],
        [S1, "s1", "entry", "restore", "{build}", "--reason", "Back."]
    );
    records!(
        when_a_human_note_is_set_then_it_records_it,
        "entry.human-note.set",
        [],
        [
            S1,
            "s1",
            "entry",
            "human-note",
            "set",
            "{ask}",
            "--text",
            &noted("Pick one.")
        ]
    );
    records!(
        when_fog_is_added_then_it_records_it,
        "fog.add",
        [],
        [S1, "s1", "fog", "add", "More fog"]
    );
    records!(
        when_fog_is_edited_then_it_records_it,
        "fog.edit",
        [],
        [S1, "s1", "fog", "edit", "{fog}", "--title", "Less unclear"]
    );
    records!(
        when_fog_is_dismissed_then_it_records_it,
        "fog.dismiss",
        [],
        [S1, "s1", "fog", "dismiss", "{fog}", "--reason", "Not real."]
    );
    records!(
        when_fog_is_promoted_then_it_records_it,
        "fog.promote",
        [],
        [
            S1,
            "s1",
            "fog",
            "promote",
            "{fog}",
            "--workflow",
            "work",
            "--status",
            "todo",
            "--next-step",
            "Do.",
            "--next-by",
            "agent"
        ]
    );
    records!(
        when_a_log_line_is_added_then_it_records_it,
        "log.add",
        [],
        [S1, "s1", "log", "add", "Decided.", "--entry", "{build}"]
    );
    records!(
        when_friction_is_recorded_then_it_records_it,
        "friction.add",
        [],
        [
            S1, "s1", "friction", "add", "error", "--key", "flaky", "--note", "Once."
        ]
    );
    records!(
        when_a_friction_policy_is_set_then_it_records_it,
        "friction.policy.set",
        [],
        [
            S1,
            "s1",
            "friction",
            "policy",
            "set",
            "error",
            "fix",
            "--scope",
            "workspace",
            "--user-said",
            "Fix them."
        ]
    );
    records!(
        when_a_checkpoint_runs_then_it_records_it,
        "checkpoint.run",
        [],
        [S1, "s1", "checkpoint", "run"]
    );
    records!(
        when_a_machine_is_added_then_it_records_it,
        "machine.add",
        [],
        ["machine", "add", "buildbox", "--reason", "The build box."]
    );

    #[test]
    fn when_a_workflow_is_deleted_then_it_records_it() {
        let connected = connected();
        connected.run(&[S1, "s1", "workflow", "create", "spare"]);

        connected.run(&[S1, "s1", "workflow", "delete", "spare"]);

        assert_eq!(last(&connected.env)["kind"], "workflow.delete");
    }

    #[test]
    fn when_entries_move_between_statuses_then_it_records_it() {
        let connected = connected();

        connected.run(&[
            S1,
            "s1",
            "workflow",
            "move-entries",
            "--from",
            "work:todo",
            "--to",
            "check:todo",
            "--reason",
            "Checks now.",
        ]);

        assert_eq!(last(&connected.env)["kind"], "workflow.move-entries");
    }

    #[test]
    fn when_statuses_merge_then_it_records_it() {
        let connected = connected();

        connected.run(&[
            S1, "s1", "workflow", "status", "merge", "work", "waiting", "--into", "doing",
            "--reason", "Simpler.",
        ]);

        assert_eq!(last(&connected.env)["kind"], "workflow.status.merge");
    }

    #[test]
    fn when_a_status_is_removed_then_it_records_it() {
        let connected = connected();

        connected.run(&[
            S1,
            "s1",
            "workflow",
            "status",
            "remove",
            "work",
            "waiting",
            "--move-to",
            "doing",
            "--reason",
            "Unused.",
        ]);

        assert_eq!(last(&connected.env)["kind"], "workflow.status.remove");
    }

    #[test]
    fn when_a_transition_is_set_then_it_records_it() {
        let connected = connected();

        connected.run(&[
            S1,
            "s1",
            "workflow",
            "transition",
            "set",
            "work",
            "--from",
            "todo",
            "--to",
            "doing",
            "--requires-reason",
        ]);

        assert_eq!(last(&connected.env)["kind"], "workflow.transition.set");
    }

    #[test]
    fn when_an_entry_is_moved_to_another_session_then_it_records_it() {
        let connected = connected();
        let started = connected.run(&["session", "start", "s2", "--harness", "codex"]);
        for pending in started["instructions"].as_array().unwrap() {
            connected.run(&[
                "--session",
                "s2",
                "instructions",
                "ack",
                pending["id"].as_str().unwrap(),
            ]);
        }
        connected.run(&["--session", "s2", "checkpoint", "run"]);
        connected.run(&[
            "--session",
            "s2",
            "checkpoint",
            "settle",
            "c1.1",
            "--outcome",
            "none",
        ]);

        connected.run(&[
            "--session",
            "s2",
            "entry",
            "move",
            "{build}",
            "--to-session",
            "s2",
            "--reason",
            "Mine.",
        ]);

        assert_eq!(last(&connected.env)["kind"], "entry.move");
    }

    #[test]
    fn when_fog_moves_to_another_session_then_it_records_it() {
        let connected = connected();
        connected.run(&["session", "start", "s2", "--harness", "codex"]);

        connected.run(&[
            S1,
            "s1",
            "fog",
            "move",
            "{fog}",
            "--to-session",
            "s2",
            "--reason",
            "Theirs.",
        ]);

        assert_eq!(last(&connected.env)["kind"], "fog.move");
    }

    #[test]
    fn when_a_friction_key_is_settled_then_it_records_it() {
        let connected = connected();
        for _ in 0..3 {
            connected.run(&[S1, "s1", "friction", "add", "error", "--key", "flaky"]);
        }

        connected.run(&[
            S1,
            "s1",
            "friction",
            "settle",
            "flaky",
            "--outcome",
            "dismissed",
            "--reason",
            "Noise.",
        ]);

        assert_eq!(last(&connected.env)["kind"], "friction.settle");
    }

    #[test]
    fn when_a_friction_policy_is_cleared_then_it_records_it() {
        let connected = connected();
        connected.run(&[
            S1,
            "s1",
            "friction",
            "policy",
            "set",
            "error",
            "fix",
            "--scope",
            "workspace",
            "--user-said",
            "Fix them.",
        ]);

        connected.run(&[
            S1,
            "s1",
            "friction",
            "policy",
            "clear",
            "error",
            "--scope",
            "workspace",
            "--user-said",
            "Never mind.",
        ]);

        assert_eq!(last(&connected.env)["kind"], "friction.policy.clear");
    }

    #[test]
    fn when_a_checkpoint_item_is_settled_then_it_records_it() {
        let connected = connected();
        connected.run(&[S1, "s1", "checkpoint", "run"]);

        connected.run(&[
            S1,
            "s1",
            "checkpoint",
            "settle",
            "c2.1",
            "--outcome",
            "still-open",
            "--note",
            "Later.",
        ]);

        assert_eq!(last(&connected.env)["kind"], "checkpoint.settle");
    }

    #[test]
    fn when_an_instruction_is_edited_then_it_records_it() {
        let connected = connected();
        let added = connected.run(&[
            S1,
            "s1",
            "instructions",
            "add",
            "Check.",
            "--layer",
            "workspace",
            "--cadence",
            "every:9",
        ]);
        let id = added["data"]["instruction"]["id"]
            .as_str()
            .unwrap()
            .to_owned();

        connected.run(&[
            S1,
            "s1",
            "instructions",
            "edit",
            &id,
            "--text",
            "Check twice.",
        ]);

        assert_eq!(last(&connected.env)["kind"], "instructions.edit");
    }

    #[test]
    fn when_a_global_instruction_is_edited_in_the_checkout_then_its_operation_names_no_workspace() {
        let connected = connected();
        let added = connected.run(&[
            S1,
            "s1",
            "instructions",
            "add",
            "Check.",
            "--layer",
            "global",
            "--cadence",
            "every:9",
        ]);
        let id = added["data"]["instruction"]["id"]
            .as_str()
            .unwrap()
            .to_owned();

        connected.run(&[
            S1,
            "s1",
            "instructions",
            "edit",
            &id,
            "--text",
            "Check twice.",
        ]);

        assert_eq!(last(&connected.env)["workspace"], Value::Null);
    }

    #[test]
    fn when_a_workspace_instruction_is_edited_then_its_operation_names_the_workspace() {
        let connected = connected();
        let added = connected.run(&[
            S1,
            "s1",
            "instructions",
            "add",
            "Check.",
            "--layer",
            "workspace",
            "--cadence",
            "every:9",
        ]);
        let id = added["data"]["instruction"]["id"]
            .as_str()
            .unwrap()
            .to_owned();

        connected.run(&[
            S1,
            "s1",
            "instructions",
            "edit",
            &id,
            "--text",
            "Check twice.",
        ]);

        assert!(last(&connected.env)["workspace"].is_string());
    }

    #[test]
    fn when_an_instruction_is_removed_then_it_records_it() {
        let connected = connected();
        let added = connected.run(&[
            S1,
            "s1",
            "instructions",
            "add",
            "Check.",
            "--layer",
            "workspace",
            "--cadence",
            "every:9",
        ]);
        let id = added["data"]["instruction"]["id"]
            .as_str()
            .unwrap()
            .to_owned();

        connected.run(&[S1, "s1", "instructions", "remove", &id, "--reason", "Done."]);

        assert_eq!(last(&connected.env)["kind"], "instructions.remove");
    }

    #[test]
    fn when_a_session_reopens_then_it_records_it() {
        let connected = connected();
        connected.start_s2();
        connected.close_s2();

        connected.run(&["session", "reopen", "s2", "--reason", "Again."]);

        assert_eq!(last(&connected.env)["kind"], "session.reopen");
    }

    #[test]
    fn when_a_session_is_deleted_and_restored_then_it_records_the_restore() {
        let connected = connected();
        connected.start_s2();
        connected.close_s2();
        connected.run(&[
            "session",
            "delete",
            "s2",
            "--user-said",
            "Yes, delete it.",
            "--reason",
            "Unused.",
        ]);

        connected.run(&["session", "restore", "s2", "--reason", "Needed."]);

        assert_eq!(last(&connected.env)["kind"], "session.restore");
    }

    #[test]
    fn when_a_session_is_deleted_then_it_records_it() {
        let connected = connected();
        connected.start_s2();
        connected.close_s2();

        connected.run(&[
            "session",
            "delete",
            "s2",
            "--user-said",
            "Yes, delete it.",
            "--reason",
            "Unused.",
        ]);

        assert_eq!(last(&connected.env)["kind"], "session.delete");
    }

    mod when_a_session_is_deleted_with_the_users_words {
        use super::*;

        fn act() -> Value {
            let connected = connected();
            connected.start_s2();
            connected.close_s2();
            connected.run(&[
                "session",
                "delete",
                "s2",
                "--user-said",
                "Yes, delete it.",
                "--reason",
                "Unused.",
            ]);
            last(&connected.env)
        }

        #[test]
        fn then_its_reason_holds_the_words() {
            assert_eq!(
                act()["body"]["reason"],
                "Unused. (the user said: \"Yes, delete it.\")"
            );
        }

        /// The body release 0.8.0 reads, pinned whole: one more field would
        /// be one it doesn't know.
        #[test]
        fn then_its_body_has_the_fields_release_0_8_0_reads() {
            let operation = act();
            let mut fields: Vec<&String> = operation["body"].as_object().unwrap().keys().collect();
            fields.sort();
            assert_eq!(
                fields,
                [
                    "carry_out",
                    "effects",
                    "expect",
                    "new",
                    "reason",
                    "session",
                    "target",
                    "v",
                    "writer"
                ]
            );
        }
    }

    #[test]
    fn when_statuses_are_set_needing_the_human_then_the_notes_file_is_kept_by_entry() {
        let connected = connected();
        connected.run(&[
            S1,
            "s1",
            "entry",
            "status",
            "{build}",
            "doing",
            "--next-step",
            "Go.",
            "--next-by",
            "agent",
        ]);
        connected.run(&[
            S1,
            "s1",
            "entry",
            "status",
            "{build}",
            "waiting",
            "--next-step",
            "Wait.",
            "--next-by",
            "agent",
        ]);
        let notes = noted_json(&format!("{{\"{}\": \"Look.\"}}", connected.ids["build"]));
        let path = connected.env.root.path().join("notes.json");
        std::fs::write(&path, &notes).unwrap();

        connected.run(&[
            S1,
            "s1",
            "workflow",
            "status",
            "set",
            "work",
            "waiting",
            "--needs-human",
            "--human-notes",
            &path.display().to_string(),
        ]);

        let operation = last(&connected.env);
        assert_eq!(
            operation["body"]["human_notes"]["notes"][0][1],
            serde_json::from_str::<Value>(&notes).unwrap()[&connected.ids["build"]]
        );
    }

    #[test]
    fn when_writes_are_recorded_then_their_machine_sequence_has_no_gaps() {
        let connected = connected();

        let seqs: Vec<i64> = outbox(&connected.env)
            .iter()
            .map(|operation| operation["machine_seq"].as_i64().unwrap())
            .collect();

        assert_eq!(seqs, (1..=seqs.len() as i64).collect::<Vec<_>>());
    }

    mod when_an_entry_is_added {
        use super::*;

        fn act() -> Value {
            let connected = connected();
            connected.run(&[
                S1,
                "s1",
                "entry",
                "add",
                "More",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--next-step",
                "Go.",
                "--next-by",
                "agent",
            ]);
            last(&connected.env)
        }

        #[test]
        fn then_the_envelope_has_every_field_the_format_names() {
            let operation = act();
            let mut fields: Vec<&String> = operation.as_object().unwrap().keys().collect();
            fields.sort();
            // Pinned: the envelope is the format every machine and the
            // service read (ADR 0015); a change needs a new `v`.
            assert_eq!(
                fields,
                [
                    "base_seq",
                    "body",
                    "kind",
                    "machine",
                    "machine_seq",
                    "op",
                    "schema",
                    "v",
                    "workspace",
                    "written_at",
                    "written_by",
                ]
            );
        }

        #[test]
        fn then_the_body_carries_the_new_rows_global_ids() {
            assert!(!act()["body"]["new"]["gids"].as_array().unwrap().is_empty());
        }

        #[test]
        fn then_the_body_carries_the_new_entrys_number() {
            assert_eq!(act()["body"]["new"]["numbers"].as_array().unwrap().len(), 1);
        }

        #[test]
        fn then_the_body_names_the_acting_session_by_global_id() {
            assert_eq!(
                act()["body"]["session"]["gid"].as_str().map(str::len),
                Some(36)
            );
        }

        #[test]
        fn then_the_body_names_its_status_by_global_id() {
            assert_eq!(
                act()["body"]["status"]["gid"].as_str().map(str::len),
                Some(36)
            );
        }
    }

    #[test]
    fn when_an_entry_moves_to_a_done_status_then_it_expects_the_move_to_finish_it() {
        let connected = connected();
        connected.run(&[
            S1,
            "s1",
            "entry",
            "status",
            "{build}",
            "doing",
            "--next-step",
            "Go.",
            "--next-by",
            "agent",
        ]);

        connected.run(&[S1, "s1", "entry", "status", "{build}", "done"]);

        assert_eq!(last(&connected.env)["body"]["expect"]["finishes"], true);
    }

    #[test]
    fn when_an_entry_moves_then_it_expects_its_old_status_by_global_id() {
        let connected = connected();
        let gid: String = {
            let store = Store::open(&connected.env.data).unwrap();
            store
                .connection()
                .query_row(
                    "SELECT st.gid FROM entries e JOIN statuses st ON st.id = e.status_id
                      WHERE 'e' || e.number = ?1",
                    [&connected.ids["build"]],
                    |row| row.get(0),
                )
                .unwrap()
        };

        connected.run(&[
            S1,
            "s1",
            "entry",
            "status",
            "{build}",
            "doing",
            "--next-step",
            "Go.",
            "--next-by",
            "agent",
        ]);

        assert_eq!(
            last(&connected.env)["body"]["expect"]["from"]["status"]["gid"],
            gid.as_str()
        );
    }

    #[test]
    fn when_a_session_starts_then_its_pending_instruction_is_named_by_global_id() {
        let connected = connected();

        connected.run(&["session", "start", "s2", "--harness", "codex"]);

        let pending = &last(&connected.env)["body"]["effects"]["pending"][0];
        assert!(
            pending["instruction"]["gid"]
                .as_str()
                .is_some_and(|gid| gid.len() == 36)
        );
    }

    #[test]
    fn when_an_instruction_is_edited_then_it_expects_its_old_text() {
        let connected = connected();
        let added = connected.run(&[
            S1,
            "s1",
            "instructions",
            "add",
            "Check.",
            "--layer",
            "workspace",
            "--cadence",
            "every:9",
        ]);
        let id = added["data"]["instruction"]["id"]
            .as_str()
            .unwrap()
            .to_owned();

        connected.run(&[
            S1,
            "s1",
            "instructions",
            "edit",
            &id,
            "--text",
            "Check twice.",
        ]);

        assert_eq!(last(&connected.env)["body"]["expect"]["text"], "Check.");
    }

    #[test]
    fn when_a_threshold_changes_then_it_expects_its_old_value() {
        let connected = connected();
        connected.run(&[
            S1,
            "s1",
            "workspace",
            "set",
            "--drift-after",
            "4",
            "--user-said",
            "Four.",
        ]);

        connected.run(&[
            S1,
            "s1",
            "workspace",
            "set",
            "--drift-after",
            "6",
            "--user-said",
            "Six.",
        ]);

        assert_eq!(last(&connected.env)["body"]["expect"]["drift_after"], 4);
    }

    #[test]
    fn when_a_session_starts_then_its_effects_hold_its_pending_start_instruction() {
        let connected = connected();

        connected.run(&["session", "start", "s2", "--harness", "codex"]);

        assert_eq!(
            last(&connected.env)["body"]["effects"]["pending"][0]["moment"],
            "start"
        );
    }

    #[test]
    fn when_a_checkpoint_runs_then_its_effects_hold_the_checkpoint() {
        let connected = connected();

        connected.run(&[S1, "s1", "checkpoint", "run"]);

        assert_eq!(
            last(&connected.env)["body"]["effects"]["checkpoints"][0]["number"],
            2
        );
    }

    #[test]
    fn when_a_body_is_read_from_a_file_then_the_operation_holds_its_text() {
        let connected = connected();
        let path = connected.env.root.path().join("body.md");
        std::fs::write(&path, "From a file.\n").unwrap();

        connected.run(&[
            S1,
            "s1",
            "entry",
            "edit",
            "{build}",
            "--body-file",
            &path.display().to_string(),
        ]);

        assert_eq!(last(&connected.env)["body"]["body"], "From a file.\n");
    }

    #[test]
    fn when_a_refused_write_is_run_then_nothing_is_recorded() {
        let connected = connected();
        let before = outbox(&connected.env).len();

        connected
            .env
            .run(&["--session", "s1", "entry", "status", "{build}", "done"]);

        assert_eq!(outbox(&connected.env).len(), before);
    }
}

mod given_a_connected_machine_and_what_stays_on_it {
    use super::*;

    #[test]
    fn when_the_skills_commands_run_then_nothing_is_recorded() {
        let connected = connected();
        let before = outbox(&connected.env).len();

        ok(&connected.env, &["skills", "status"]);
        connected.env.run(&["skills", "ack"]);

        assert_eq!(outbox(&connected.env).len(), before);
    }

    #[test]
    fn when_its_sync_status_is_read_then_nothing_is_recorded() {
        let connected = connected();
        let before = outbox(&connected.env).len();

        ok(&connected.env, &["sync", "status"]);

        assert_eq!(outbox(&connected.env).len(), before);
    }

    #[test]
    fn when_reads_run_then_nothing_is_recorded() {
        let connected = connected();
        let before = outbox(&connected.env).len();

        ok(&connected.env, &["entry", "list"]);
        ok(&connected.env, &["session", "list"]);

        assert_eq!(outbox(&connected.env).len(), before);
    }

    #[test]
    fn when_it_disconnects_then_nothing_is_recorded() {
        let connected = connected();
        let before = outbox(&connected.env).len();

        ok(&connected.env, &["sync", "disconnect", "--reason", "Done."]);

        assert_eq!(outbox(&connected.env).len(), before);
    }
}

mod given_a_machine_that_isnt_connected {
    use super::*;

    #[test]
    fn when_it_writes_then_nothing_is_recorded() {
        let env = Env::with_session();

        env.write(&[
            "entry",
            "add",
            "Work",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);

        assert!(outbox(&env).is_empty());
    }
}
