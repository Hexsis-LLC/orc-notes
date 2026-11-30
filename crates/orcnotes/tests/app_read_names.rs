//! The CLI's `--json` for friction and checkpoints uses the field names of
//! the core reads the desktop app uses, `friction::overview` and
//! `checkpoint::for_session`, so the app and the CLI describe them the same
//! way (spec FR-049, AC-048; ADR 0010).

mod support;

use orcnotes_core::checkpoint::{self, SessionCheckpoints};
use orcnotes_core::friction::{self, FrictionOverview};
use orcnotes_core::{Store, session, workspace};
use serde_json::Value;
use support::Env;

const KEY: &str = "shell:quote";

/// Session s1, where `shell:quote` reached the threshold and was surfaced,
/// and whose second checkpoint `checkpoint run` opened.
mod given_a_surfaced_friction_key_and_an_open_checkpoint {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        for _ in 0..3 {
            env.write(&["friction", "add", "shell", "--key", KEY]);
        }
        env.write(&[
            "friction",
            "settle",
            KEY,
            "--outcome",
            "surfaced",
            "--note",
            "proposed a quoting helper",
        ]);
        env.write(&["checkpoint", "run"]);
        env
    }

    #[test]
    fn when_friction_list_runs_then_its_keys_hold_the_overviews_key_fields_but_settlements() {
        let env = setup();
        let overview = core_overview(&env);
        let mut expected = fields(&overview["keys"][0]);
        expected.retain(|field| field != "settlements");

        let listed = env.json(&["friction", "list"]);

        assert_eq!(fields(&listed["data"]["keys"][0]), expected);
    }

    #[test]
    fn when_friction_show_runs_then_its_settlements_hold_the_overviews_settlement_fields() {
        let env = setup();
        let overview = core_overview(&env);

        let shown = env.json(&["friction", "show", KEY]);

        assert_eq!(
            fields(&shown["data"]["settlements"][0]),
            fields(&overview["keys"][0]["settlements"][0])
        );
    }

    #[test]
    fn when_friction_policy_runs_then_its_policies_hold_the_overviews_policy_fields() {
        let env = setup();
        let overview = core_overview(&env);

        let policies = env.json(&["friction", "policy"]);

        assert_eq!(
            fields(&policies["data"]["policies"][0]),
            fields(&overview["policies"][0])
        );
    }

    mod when_checkpoint_show_runs {
        use super::*;

        /// `checkpoint show`'s data and the core read's, as JSON.
        fn act() -> (Value, Value) {
            let env = setup();
            let checkpoints = core_checkpoints(&env);
            let shown = env.json(&["--session", "s1", "checkpoint", "show"]);
            (shown["data"].clone(), checkpoints)
        }

        #[test]
        fn then_its_checkpoint_holds_the_core_reads_open_checkpoint_fields() {
            let (shown, checkpoints) = act();
            assert_eq!(
                fields(&shown["checkpoint"]),
                fields(&checkpoints["checkpoint"])
            );
        }

        #[test]
        fn then_its_items_hold_the_core_reads_item_fields() {
            let (shown, checkpoints) = act();
            assert_eq!(
                fields(&shown["checkpoint"]["items"][0]),
                fields(&checkpoints["checkpoint"]["items"][0])
            );
        }
    }

    #[test]
    fn when_checkpoint_list_runs_then_its_checkpoints_hold_the_core_reads_checkpoints_fields() {
        let env = setup();
        let checkpoints = core_checkpoints(&env);

        let listed = env.json(&["--session", "s1", "checkpoint", "list"]);

        assert_eq!(
            fields(&listed["data"]["checkpoints"][0]),
            fields(&checkpoints["checkpoints"][0])
        );
    }
}

/// `friction::overview` of the environment's workspace, as JSON.
fn core_overview(env: &Env) -> Value {
    let overview: FrictionOverview = Store::open(&env.data)
        .unwrap()
        .read(|tx| {
            let found = workspace::find_by_name(tx, "repo")?;
            friction::overview(tx, &found)
        })
        .unwrap();
    serde_json::to_value(overview).unwrap()
}

/// `checkpoint::for_session` of the session s1, as JSON.
fn core_checkpoints(env: &Env) -> Value {
    let checkpoints: SessionCheckpoints = Store::open(&env.data)
        .unwrap()
        .read(|tx| {
            let found = workspace::find_by_name(tx, "repo")?;
            let s1 = session::find(tx, &found, "s1")?;
            checkpoint::for_session(tx, &s1)
        })
        .unwrap();
    serde_json::to_value(checkpoints).unwrap()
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
