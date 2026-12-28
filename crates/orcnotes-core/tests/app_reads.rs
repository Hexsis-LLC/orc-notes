//! The reads the desktop app needs to show friction and checkpoints
//! read-only, `friction::overview` and `checkpoint::for_session`, return the
//! fields ADR 0010's read contract names, under the field names the CLI's
//! `--json` uses for the same data (spec FR-048, FR-049, AC-048).

mod support;

use orcnotes_core::checkpoint::{self, SessionCheckpoints};
use orcnotes_core::friction::{self, FrictionOverview, Mode, Outcome, PolicySource, Scope};
use orcnotes_core::session::Session;
use orcnotes_core::session_work;
use orcnotes_core::types::Reason;
use serde_json::Value;
use support::{
    TestWorkspace, ack_all, record_friction, set_friction_policy, settle_friction, start_session,
};

const SETTLED: &str = "shell:quote-in-log-text";
const PENDING: &str = "error:cargo-lock-busy";

/// Session s1, where `shell:quote-in-log-text` reached the threshold and
/// was surfaced, `error:cargo-lock-busy` is pending, and the workspace's
/// policy for `shell` is `fix`.
mod given_a_settled_key_a_pending_key_and_a_workspace_policy_for_shell {
    use super::*;

    fn setup() -> TestWorkspace {
        let (mut test, s1) = with_s1();
        for _ in 0..3 {
            record_friction(&mut test, &s1, "shell", SETTLED);
        }
        let surfaced = Outcome::Surfaced {
            note: Reason::new("proposed a quoting helper", "note").unwrap(),
        };
        settle_friction(&mut test, &s1, SETTLED, &surfaced).unwrap();
        set_friction_policy(
            &mut test,
            Scope::Workspace,
            Some("shell"),
            Some("fix"),
            "fix shell friction",
        )
        .unwrap();
        for _ in 0..3 {
            record_friction(&mut test, &s1, "error", PENDING);
        }
        test
    }

    mod when_the_friction_overview_is_read {
        use super::*;

        fn act() -> FrictionOverview {
            let mut test = setup();
            let workspace = test.workspace.clone();
            test.read(|tx| friction::overview(tx, &workspace))
        }

        #[test]
        fn then_it_holds_exactly_keys_and_policies() {
            assert_eq!(fields(&json(&act())), ["keys", "policies"]);
        }

        #[test]
        fn then_each_key_has_exactly_the_contract_fields() {
            assert_eq!(
                fields(&json(&act())["keys"][0]),
                [
                    "count",
                    "key",
                    "kind",
                    "last_outcome",
                    "pending_session",
                    "settlements",
                    "state",
                    "threshold",
                    "total"
                ]
            );
        }

        #[test]
        fn then_a_keys_settlement_has_exactly_the_fields_friction_show_gives_it() {
            let overview = json(&act());
            let settled = key(&overview, SETTLED);
            assert_eq!(
                fields(&settled["settlements"][0]),
                [
                    "count",
                    "instruction",
                    "key",
                    "kind",
                    "link",
                    "note",
                    "outcome",
                    "reason",
                    "session",
                    "settled_at"
                ]
            );
        }

        #[test]
        fn then_it_lists_the_settled_keys_one_settlement() {
            let overview = act();
            let settled = overview
                .keys
                .iter()
                .find(|key| key.key.key == SETTLED)
                .unwrap();
            assert_eq!(settled.settlements.len(), 1);
        }

        #[test]
        fn then_the_pending_key_is_pending_in_s1() {
            let overview = act();
            let pending = overview
                .keys
                .iter()
                .find(|key| key.key.key == PENDING)
                .unwrap();
            assert_eq!(pending.key.pending_session.as_deref(), Some("s1"));
        }

        #[test]
        fn then_it_gives_the_effective_policy_of_each_of_the_six_kinds() {
            assert_eq!(act().policies.len(), 6);
        }

        #[test]
        fn then_each_policy_has_exactly_kind_mode_and_source() {
            assert_eq!(
                fields(&json(&act())["policies"][0]),
                ["kind", "mode", "source"]
            );
        }

        #[test]
        fn then_shells_policy_is_fix_from_the_workspaces_policy_for_shell() {
            let overview = act();
            let shell = overview
                .policies
                .iter()
                .find(|policy| policy.kind.as_str() == "shell")
                .unwrap();
            assert_eq!(
                (shell.policy.mode, shell.policy.source),
                (Mode::Fix, PolicySource::WorkspaceKind)
            );
        }
    }
}

/// Session s1, whose first checkpoint c1 is settled and whose second, c2,
/// `checkpoint run` opened.
mod given_a_session_with_a_settled_checkpoint_and_an_open_one {
    use super::*;

    fn setup() -> (TestWorkspace, Session) {
        let (mut test, s1) = with_s1();
        let workspace = test.workspace.clone();
        test.write(|tx| session_work::run_checkpoint(tx, &workspace, &s1));
        (test, s1)
    }

    mod when_its_checkpoints_are_read {
        use super::*;

        fn act() -> SessionCheckpoints {
            let (mut test, s1) = setup();
            test.read(|tx| checkpoint::for_session(tx, &s1))
        }

        #[test]
        fn then_they_hold_exactly_checkpoint_and_checkpoints() {
            assert_eq!(fields(&json(&act())), ["checkpoint", "checkpoints"]);
        }

        #[test]
        fn then_the_open_checkpoint_is_c2() {
            assert_eq!(act().checkpoint.map(|open| open.id), Some("c2".to_owned()));
        }

        #[test]
        fn then_the_open_checkpoint_has_exactly_the_fields_checkpoint_show_gives_it() {
            assert_eq!(
                fields(&json(&act())["checkpoint"]),
                [
                    "id",
                    "items",
                    "opened_at",
                    "opened_reason",
                    "session",
                    "settled_at"
                ]
            );
        }

        #[test]
        fn then_each_open_item_has_exactly_the_contract_fields() {
            assert_eq!(
                fields(&json(&act())["checkpoint"]["items"][0]),
                [
                    "alternatives",
                    "id",
                    "kind",
                    "note",
                    "outcome",
                    "outcomes",
                    "settle",
                    "settled_at",
                    "settled_by",
                    "state",
                    "subject",
                    "text"
                ]
            );
        }

        #[test]
        fn then_it_lists_c1_and_c2_oldest_first() {
            let ids: Vec<String> = act()
                .checkpoints
                .into_iter()
                .map(|summary| summary.id)
                .collect();
            assert_eq!(ids, ["c1", "c2"]);
        }

        #[test]
        fn then_each_listed_checkpoint_has_exactly_the_fields_checkpoint_list_gives_it() {
            assert_eq!(
                fields(&json(&act())["checkpoints"][0]),
                [
                    "id",
                    "items",
                    "opened_at",
                    "opened_reason",
                    "pending",
                    "session",
                    "settled_at"
                ]
            );
        }
    }
}

mod given_a_session_whose_checkpoints_are_all_settled {
    use super::*;

    #[test]
    fn when_its_checkpoints_are_read_then_none_is_open() {
        let (mut test, s1) = with_s1();

        let read = test.read(|tx| checkpoint::for_session(tx, &s1));

        assert_eq!(read.checkpoint, None);
    }
}

/// The baseline with session s1, its first checkpoint settled and its
/// start instructions acknowledged.
fn with_s1() -> (TestWorkspace, Session) {
    let mut test = TestWorkspace::new();
    let s1 = start_session(&mut test, "s1");
    ack_all(&mut test, "s1");
    (test, s1)
}

fn json(value: &impl serde::Serialize) -> Value {
    serde_json::to_value(value).unwrap()
}

/// The keys of a JSON object, sorted.
fn fields(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value
        .as_object()
        .unwrap_or_else(|| panic!("not an object: {value}"))
        .keys()
        .cloned()
        .collect();
    keys.sort();
    keys
}

/// The key named `name` in an overview's JSON.
fn key<'a>(overview: &'a Value, name: &str) -> &'a Value {
    overview["keys"]
        .as_array()
        .unwrap()
        .iter()
        .find(|key| key["key"] == name)
        .unwrap_or_else(|| panic!("no key {name} in {overview}"))
}
