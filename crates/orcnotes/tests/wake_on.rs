//! Wake triggers through the CLI (wake-triggers-deadlines FR-020 to FR-031):
//! `--wake-on <entry>` parks an entry until another one finishes, a park
//! needs `--reason`, and the refusals' advice runs as written.

mod support;

use serde_json::{Value, json};
use support::sync_service::SyncService;
use support::{Env, Run};

/// Session s1 holding e1 "Ship the release" and e2 "Review the release",
/// both in `work`/`doing`.
fn setup() -> Env {
    let env = Env::with_session();
    for title in ["Ship the release", "Review the release"] {
        env.write(&[
            "entry",
            "add",
            title,
            "--workflow",
            "work",
            "--status",
            "doing",
        ]);
    }
    env
}

/// Runs `args` as s1 with `--json`, whatever its outcome.
fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

/// [`s1`] without `--json`, requiring success.
fn s1_text(env: &Env, args: &[&str]) -> String {
    let mut all = vec!["--session", "s1"];
    all.extend_from_slice(args);
    env.ok(&all).stdout
}

/// `entry next e1` with `extra` after its next step and owner.
fn next_e1<'a>(extra: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec![
        "entry",
        "next",
        "e1",
        "--next-step",
        "Ship once reviewed.",
        "--next-by",
        "agent",
    ];
    args.extend_from_slice(extra);
    args
}

/// Parks e1 until e2 finishes through `entry next`.
fn park_on_e2(env: &Env) -> Run {
    s1(
        env,
        &next_e1(&["--wake-on", "e2", "--reason", "Waits on the review."]),
    )
}

fn e1(env: &Env) -> Value {
    env.json(&["entry", "show", "e1"])["data"]["entry"].clone()
}

fn finish_e2(env: &Env) {
    env.write(&["entry", "status", "e2", "done"]);
}

fn assert_refused(run: &Run, code: &str) {
    assert_eq!(
        (run.code, run.json()["error"]["code"].as_str()),
        (1, Some(code)),
        "{}",
        run.stdout
    );
}

/// The one `orcnotes …` command `run`'s refusal quotes in backticks.
fn advised(run: &Run) -> String {
    let message = run.json()["error"]["message"].as_str().unwrap().to_owned();
    let found: Vec<&str> = message
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|quoted| quoted.starts_with("orcnotes "))
        .collect();
    assert_eq!(found.len(), 1, "{message}");
    found[0].to_owned()
}

/// Runs an advised command with `--json`, a reason for `<text>`, `3d` for
/// `<when>`, and `agent` for `<owner>`.
fn follow(env: &Env, command: &str) -> Run {
    let mut words: Vec<&str> = vec!["--json"];
    words.extend(command.split_whitespace().skip(1).map(|word| match word {
        "<text>" => "Waits on the review.",
        "<when>" => "3d",
        "<owner>" => "agent",
        word => word,
    }));
    env.run(&words)
}

mod given_two_unfinished_entries {
    use super::*;

    #[test]
    fn when_one_is_parked_on_the_other_through_entry_next_then_it_waits_on_the_other() {
        let env = setup();
        park_on_e2(&env);
        assert_eq!(
            e1(&env)["wake_on"],
            json!({"entry": "e2", "title": "Review the release", "finished": false})
        );
    }

    #[test]
    fn when_one_is_parked_on_the_other_then_it_is_parked() {
        let env = setup();
        park_on_e2(&env);
        assert_eq!(e1(&env)["parked"], json!(true));
    }

    #[test]
    fn when_one_is_parked_on_the_other_then_its_park_reason_is_kept() {
        let env = setup();
        park_on_e2(&env);
        assert_eq!(e1(&env)["park_reason"], json!("Waits on the review."));
    }

    #[test]
    fn when_one_is_parked_on_the_other_then_it_is_blocked_by_the_other() {
        let env = setup();
        park_on_e2(&env);
        assert_eq!(e1(&env)["blocked_by"], json!(["e2"]));
    }

    #[test]
    fn when_one_is_parked_on_the_other_then_the_output_says_the_link_was_added() {
        let env = setup();
        let out = s1_text(
            &env,
            &next_e1(&["--wake-on", "e2", "--reason", "Waits on the review."]),
        );
        assert!(
            out.contains(
                "It is now blocked by e2, the entry it waits on, as the park added that link."
            ),
            "{out}"
        );
    }

    #[test]
    fn when_one_is_touched_with_a_wake_trigger_then_it_waits_on_the_other() {
        let env = setup();
        s1(
            &env,
            &[
                "entry",
                "touch",
                "e1",
                "--note",
                "Waits on the review.",
                "--wake-on",
                "e2",
            ],
        );
        assert_eq!(e1(&env)["wake_on"]["entry"], json!("e2"));
    }

    #[test]
    fn when_one_moves_status_with_a_wake_trigger_then_it_waits_on_the_other() {
        let env = setup();
        s1(
            &env,
            &[
                "entry",
                "status",
                "e1",
                "waiting",
                "--next-step",
                "Ship once reviewed.",
                "--next-by",
                "agent",
                "--wake-on",
                "e2",
                "--reason",
                "Waits on the review.",
            ],
        );
        assert_eq!(e1(&env)["wake_on"]["entry"], json!("e2"));
    }

    #[test]
    fn when_one_is_parked_without_a_reason_then_it_is_refused_as_reason_required() {
        let run = s1(&setup(), &next_e1(&["--wake-on", "e2"]));
        assert_refused(&run, "REASON_REQUIRED");
    }

    #[test]
    fn when_the_advice_of_a_park_without_a_reason_is_followed_then_it_waits_on_the_other() {
        let env = setup();
        let refused = s1(&env, &next_e1(&["--wake-on", "e2"]));

        let run = follow(&env, &advised(&refused));

        assert_eq!(
            (run.code, e1(&env)["wake_on"]["entry"].clone()),
            (0, json!("e2")),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_one_is_parked_on_itself_then_it_is_refused_as_link_self() {
        let run = s1(
            &setup(),
            &next_e1(&["--wake-on", "e1", "--reason", "Waits on itself."]),
        );
        assert_refused(&run, "LINK_SELF");
    }

    #[test]
    fn when_one_is_parked_on_a_missing_entry_then_it_is_refused_as_entry_not_found() {
        let run = s1(
            &setup(),
            &next_e1(&["--wake-on", "e9", "--reason", "Waits on nothing."]),
        );
        assert_refused(&run, "ENTRY_NOT_FOUND");
    }
}

mod given_the_other_entry_finished {
    use super::*;

    fn finished() -> Env {
        let env = setup();
        finish_e2(&env);
        env
    }

    #[test]
    fn when_one_is_parked_on_it_then_it_is_refused_as_wake_on_finished() {
        let run = park_on_e2(&finished());
        assert_refused(&run, "WAKE_ON_FINISHED");
    }

    #[test]
    fn when_the_advice_of_that_refusal_is_followed_then_it_is_parked_until_a_time() {
        let env = finished();
        let refused = park_on_e2(&env);

        let run = follow(&env, &advised(&refused));

        assert_eq!(
            (run.code, e1(&env)["revisit_at"].is_string()),
            (0, true),
            "{}",
            run.stdout
        );
    }
}

mod given_an_entry_parked_on_another {
    use super::*;

    fn parked() -> Env {
        let env = setup();
        park_on_e2(&env);
        env
    }

    #[test]
    fn when_shown_then_its_line_says_it_is_parked_until_the_other_finishes() {
        let env = parked();
        let out = env.ok(&["entry", "show", "e1"]).stdout;
        assert!(out.contains("parked until e2 finishes"), "{out}");
    }

    #[test]
    fn when_shown_then_it_prints_its_park_reason() {
        let env = parked();
        let out = env.ok(&["entry", "show", "e1"]).stdout;
        assert!(out.contains("park reason: Waits on the review."), "{out}");
    }

    #[test]
    fn when_listed_then_its_line_says_it_is_parked_until_the_other_finishes() {
        let env = parked();
        let out = env.ok(&["entry", "list"]).stdout;
        assert!(out.contains("parked until e2 finishes"), "{out}");
    }

    #[test]
    fn when_the_other_finishes_then_it_is_no_longer_parked() {
        let env = parked();
        finish_e2(&env);
        assert_eq!(e1(&env)["parked"], json!(false));
    }

    #[test]
    fn when_the_other_finishes_then_its_wake_trigger_shows_finished() {
        let env = parked();
        finish_e2(&env);
        assert_eq!(e1(&env)["wake_on"]["finished"], json!(true));
    }

    #[test]
    fn when_the_other_finishes_then_the_next_checkpoint_raises_blocker_finished_for_it() {
        let env = parked();
        finish_e2(&env);
        let run = s1(&env, &["checkpoint", "run"]);
        let items: Vec<(Value, Value)> = run.json()["data"]["checkpoint"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| (item["kind"].clone(), item["subject"].clone()))
            .collect();
        assert!(
            items.contains(&(json!("blocker_finished"), json!("e1"))),
            "{items:?}"
        );
    }

    #[test]
    fn when_it_is_unlinked_from_the_other_then_it_no_longer_waits_on_it() {
        let env = parked();
        s1(
            &env,
            &[
                "entry",
                "unlink",
                "e1",
                "--blocked-by",
                "e2",
                "--reason",
                "Review dropped.",
            ],
        );
        assert_eq!(e1(&env)["wake_on"], Value::Null);
    }

    #[test]
    fn when_it_is_unlinked_from_the_other_then_the_output_says_nothing_parks_it_now() {
        let env = parked();
        let out = s1_text(
            &env,
            &[
                "entry",
                "unlink",
                "e1",
                "--blocked-by",
                "e2",
                "--reason",
                "Review dropped.",
            ],
        );
        assert!(
            out.contains("e2 was the entry it waited on, so that wake trigger is cleared; nothing parks it now."),
            "{out}"
        );
    }

    #[test]
    fn when_its_next_step_changes_without_a_park_then_its_park_reason_is_cleared() {
        let env = parked();
        s1(&env, &next_e1(&[]));
        assert_eq!(e1(&env)["park_reason"], Value::Null);
    }
}

mod given_an_entry_parked_on_another_or_a_time {
    use super::*;

    #[test]
    fn when_shown_then_its_line_names_both() {
        let env = setup();
        s1(
            &env,
            &next_e1(&[
                "--wake-on",
                "e2",
                "--revisit",
                "2999-01-31",
                "--reason",
                "Waits on the review.",
            ]),
        );
        let out = env.ok(&["entry", "show", "e1"]).stdout;
        assert!(
            out.contains("parked until e2 finishes or 2999-01-31T00:00:00.000Z"),
            "{out}"
        );
    }
}

mod given_the_macs_entry_parked_on_another_held_in_the_pcs_copy {
    use super::*;

    fn connect(env: &Env, service: &SyncService, name: &str) {
        let (_, token) = service.add_machine(name);
        env.ok(&[
            "sync",
            "connect",
            &service.url(),
            "--token",
            &token,
            "--share-workspaces",
        ]);
        env.ok(&["sync", "now"]);
    }

    /// The Mac's workspace `repo` with e1 parked until e2 finishes, sent,
    /// and fetched into the PC's copy of the Mac.
    fn copied() -> (SyncService, Env) {
        let service = SyncService::start();
        let mac = setup();
        park_on_e2(&mac);
        connect(&mac, &service, "mac");
        let pc = Env::new();
        pc.run_with(&pc.outside(), &["init", "--workspace", "notes"], &[]);
        connect(&pc, &service, "pc");
        (service, pc)
    }

    fn shown(pc: &Env) -> Value {
        pc.run_with(
            &pc.outside(),
            &[
                "--json",
                "entry",
                "show",
                "e1",
                "--workspace",
                "repo",
                "--machine",
                "mac",
            ],
            &[],
        )
        .json()["data"]["entry"]
            .clone()
    }

    #[test]
    fn when_the_pc_shows_it_from_the_copy_then_it_waits_on_the_macs_other_entry() {
        let (_service, pc) = copied();
        assert_eq!(shown(&pc)["wake_on"]["entry"], json!("e2"));
    }

    #[test]
    fn when_the_pc_shows_it_from_the_copy_then_it_has_its_park_reason() {
        let (_service, pc) = copied();
        assert_eq!(shown(&pc)["park_reason"], json!("Waits on the review."));
    }
}

// A status named `-x` reads as a flag, so the park's advice gives the
// positional arguments after `--`.
mod given_a_status_named_dash_x_reached_from_doing {
    use super::*;

    /// [`setup`], with `-x` in `work`, reached from `doing`.
    fn dash_x() -> Env {
        let env = setup();
        env.write(&[
            "workflow",
            "status",
            "add",
            "--group",
            "in_progress",
            "--",
            "work",
            "-x",
        ]);
        env.write(&[
            "workflow",
            "transition",
            "add",
            "work",
            "--from",
            "doing",
            "--to=-x",
        ]);
        env
    }

    /// Moves e1 to `-x`, parked on e2 without a reason.
    fn park_into_dash_x(env: &Env) -> Run {
        s1(
            env,
            &[
                "entry",
                "status",
                "--next-step",
                "Ship once reviewed.",
                "--next-by",
                "agent",
                "--wake-on",
                "e2",
                "--",
                "e1",
                "-x",
            ],
        )
    }

    #[test]
    fn when_e1_is_parked_into_it_without_a_reason_then_the_advice_gives_the_status_after_a_double_dash()
     {
        let refused = park_into_dash_x(&dash_x());
        assert_eq!(
            advised(&refused),
            "orcnotes entry status --wake-on e2 --reason <text> --next-step <text> --next-by <owner> --session s1 -- e1 -x"
        );
    }

    #[test]
    fn when_that_advice_is_followed_then_e1_waits_on_e2() {
        let env = dash_x();
        let refused = park_into_dash_x(&env);

        let run = follow(&env, &advised(&refused));

        assert_eq!(
            (run.code, e1(&env)["wake_on"]["entry"].clone()),
            (0, json!("e2")),
            "{}",
            run.stdout
        );
    }
}

// `entry status` into the status the entry is already in moves nothing,
// so it can't park it either: its advice names the `entry next` that does
// (review round 1 of #228, M1).
mod given_e1_already_in_doing {
    use super::*;

    /// `entry status e1 doing` with a next step and `extra`.
    fn status_doing<'a>(extra: &[&'a str]) -> Vec<&'a str> {
        let mut args = vec![
            "entry",
            "status",
            "e1",
            "doing",
            "--next-step",
            "Ship once reviewed.",
            "--next-by",
            "agent",
        ];
        args.extend_from_slice(extra);
        args
    }

    #[test]
    fn when_it_is_parked_on_e2_without_a_reason_then_the_advice_as_printed_parks_it() {
        let env = setup();
        let refused = s1(&env, &status_doing(&["--wake-on", "e2"]));

        let run = follow(&env, &advised(&refused));

        assert_eq!(
            (run.code, e1(&env)["wake_on"]["entry"].clone()),
            (0, json!("e2")),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_it_is_parked_on_e2_with_a_reason_then_the_advice_as_printed_parks_it() {
        let env = setup();
        let refused = s1(
            &env,
            &status_doing(&["--wake-on", "e2", "--reason", "Waits on the review."]),
        );

        let run = follow(&env, &advised(&refused));

        assert_eq!(
            (run.code, e1(&env)["wake_on"]["entry"].clone()),
            (0, json!("e2")),
            "{}",
            run.stdout
        );
    }

    #[test]
    fn when_it_is_parked_on_e2_with_a_reason_then_it_isnt_refused_as_no_change() {
        let refused = s1(
            &setup(),
            &status_doing(&["--wake-on", "e2", "--reason", "Waits on the review."]),
        );
        assert_ne!(refused.json()["error"]["code"], json!("NO_CHANGE"));
    }

    #[test]
    fn when_it_is_parked_for_3_days_with_a_reason_then_the_advice_as_printed_parks_it() {
        let env = setup();
        let refused = s1(
            &env,
            &status_doing(&["--revisit", "3d", "--reason", "Waits on the review."]),
        );

        let run = follow(&env, &advised(&refused));

        assert_eq!(
            (run.code, e1(&env)["revisit_at"].is_string()),
            (0, true),
            "{}",
            run.stdout
        );
    }
}

// `--reason` on `entry next` is the park's reason, so without a park it
// would be dropped (review round 1 of #228, L1).
mod given_e1_with_no_park {
    use super::*;

    fn next_with_reason_alone(env: &Env) -> Run {
        s1(env, &next_e1(&["--reason", "Waits on the review."]))
    }

    #[test]
    fn when_its_next_step_changes_with_a_reason_and_no_park_then_it_is_refused_as_invalid_input() {
        let run = next_with_reason_alone(&setup());
        assert_refused(&run, "INVALID_INPUT");
    }

    #[test]
    fn when_the_advice_of_that_refusal_is_followed_then_its_next_step_changes() {
        let env = setup();
        let refused = next_with_reason_alone(&env);

        let run = follow(&env, &advised(&refused));

        assert_eq!(
            (run.code, e1(&env)["next_step"].clone()),
            (0, json!("Waits on the review.")),
            "{}",
            run.stdout
        );
    }
}

// A park ends for good once its trigger finishes: reopening the trigger
// doesn't park the entry again (review round 1 of #228, L2).
mod given_e1_parked_on_e2_which_finished_and_was_reopened {
    use super::*;

    fn reopened() -> Env {
        let env = setup();
        park_on_e2(&env);
        finish_e2(&env);
        env.write(&[
            "entry",
            "reopen",
            "e2",
            "--reason",
            "The review found more.",
            "--next-step",
            "Review it again.",
            "--next-by",
            "agent",
        ]);
        env
    }

    #[test]
    fn when_e1_is_shown_then_it_isnt_parked() {
        let env = reopened();
        assert_eq!(e1(&env)["parked"], json!(false));
    }

    #[test]
    fn when_e1_is_shown_then_its_wake_trigger_shows_finished() {
        let env = reopened();
        assert_eq!(e1(&env)["wake_on"]["finished"], json!(true));
    }

    #[test]
    fn when_e1_is_parked_on_e2_again_then_it_is_parked() {
        let env = reopened();
        park_on_e2(&env);
        assert_eq!(e1(&env)["parked"], json!(true));
    }

    mod when_e1_is_parked_on_e2_again_with_the_same_step_and_reason {
        use super::*;

        /// e1's versions before and after the park, which differs from
        /// the earlier one only in the trigger's version it waits after
        /// (review of #239's CI failure at 4df351a1).
        fn act() -> (Vec<Value>, Vec<Value>) {
            let env = reopened();
            let before = versions(&env);
            park_on_e2(&env);
            (before, versions(&env))
        }

        fn versions(env: &Env) -> Vec<Value> {
            env.json(&["entry", "history", "e1"])["data"]["versions"]
                .as_array()
                .unwrap()
                .clone()
        }

        #[test]
        fn then_it_writes_a_version() {
            let (before, after) = act();
            assert_eq!(after.len(), before.len() + 1, "{after:?}");
        }

        #[test]
        fn then_its_version_names_wake_on_as_changed() {
            let (_, after) = act();
            let changed = &after.last().unwrap()["changed"];
            assert_eq!(changed, &json!(["wake_on"]), "{changed}");
        }
    }
}
