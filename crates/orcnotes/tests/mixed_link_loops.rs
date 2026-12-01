//! Loops over "part of" and "blocked by" together (issue #66;
//! retro-findings FR-047 to FR-049, AC-013): a link that would make an entry
//! wait on something that waits on it is refused with `LINK_LOOP`, naming
//! the chain, on every path that makes links.

mod support;

use serde_json::{Value, json};
use support::{Env, Run};

/// Session s1 holding e1 "parent" and e2 "child", part of e1.
fn setup() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "parent",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    env.write(&[
        "entry",
        "add",
        "child",
        "--workflow",
        "work",
        "--status",
        "todo",
        "--part-of",
        "e1",
    ]);
    env
}

fn s1(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

fn code(run: &Run) -> Value {
    run.json()["error"]["code"].clone()
}

mod given_a_child_of_a_parent {
    use super::*;

    mod when_the_child_is_linked_as_blocked_by_its_parent {
        use super::*;

        fn act() -> (Env, Run) {
            let env = setup();
            let run = s1(&env, &["entry", "link", "e2", "--blocked-by", "e1"]);
            (env, run)
        }

        #[test]
        fn then_it_is_refused_as_a_link_loop() {
            assert_eq!(code(&act().1), json!("LINK_LOOP"));
        }

        #[test]
        fn then_its_path_names_the_parent_link_and_the_new_link() {
            assert_eq!(
                act().1.json()["error"]["details"]["path"],
                json!([
                    {"from": "e2", "kind": "part_of", "to": "e1"},
                    {"from": "e2", "kind": "blocked_by", "to": "e1"},
                ])
            );
        }

        #[test]
        fn then_the_child_gains_no_blocker() {
            let (env, _run) = act();
            assert_eq!(
                env.json(&["entry", "show", "e2"])["data"]["entry"]["blocked_by"],
                json!([])
            );
        }
    }

    #[test]
    fn when_the_parent_is_linked_as_blocked_by_its_child_then_it_goes_through() {
        // The parent waits on its child anyway; being blocked by it closes
        // no loop.
        let env = setup();
        let run = s1(&env, &["entry", "link", "e1", "--blocked-by", "e2"]);
        assert_eq!(run.code, 0, "{}", run.stdout);
    }

    #[test]
    fn when_a_new_entry_is_added_under_the_child_and_blocked_by_the_parent_then_it_is_refused_as_a_link_loop()
     {
        // The new entry would wait on the parent as its blocker, while the
        // parent waits on it through the child.
        let env = setup();
        let run = s1(
            &env,
            &[
                "entry",
                "add",
                "other",
                "--workflow",
                "work",
                "--status",
                "todo",
                "--part-of",
                "e2",
                "--blocked-by",
                "e1",
            ],
        );
        assert_eq!(code(&run), json!("LINK_LOOP"));
    }
}

mod given_a_child_blocked_by_another_entry {
    use super::*;

    /// [`setup`], with e3 "gate", and e2, the child of e1, blocked by e3.
    fn blocked() -> Env {
        let env = setup();
        env.write(&[
            "entry",
            "add",
            "gate",
            "--workflow",
            "work",
            "--status",
            "todo",
        ]);
        env.write(&["entry", "link", "e2", "--blocked-by", "e3"]);
        env
    }

    mod when_the_parent_is_put_under_the_blocking_entry {
        use super::*;

        fn act() -> Run {
            // e1 part of e3 makes e3 wait on e1, which waits on its child
            // e2, which waits on e3.
            s1(&blocked(), &["entry", "link", "e1", "--part-of", "e3"])
        }

        #[test]
        fn then_it_is_refused_as_a_link_loop() {
            assert_eq!(code(&act()), json!("LINK_LOOP"));
        }

        #[test]
        fn then_its_path_runs_through_the_child() {
            assert_eq!(
                act().json()["error"]["details"]["path"],
                json!([
                    {"from": "e2", "kind": "blocked_by", "to": "e3"},
                    {"from": "e2", "kind": "part_of", "to": "e1"},
                    {"from": "e1", "kind": "part_of", "to": "e3"},
                ])
            );
        }
    }

    #[test]
    fn when_the_blocking_entry_is_put_under_the_parent_then_it_goes_through() {
        // e3 part of e1 only makes e1 wait on e3 as well.
        let env = blocked();
        let run = s1(&env, &["entry", "link", "e3", "--part-of", "e1"]);
        assert_eq!(run.code, 0, "{}", run.stdout);
    }
}

mod given_a_mixed_loop_already_in_the_database {
    use super::*;

    #[test]
    fn when_an_unrelated_edit_touches_it_then_it_goes_through() {
        let env = setup();
        env.sql(
            "INSERT INTO links (entry_id, kind, target_id)
             SELECT c.id, 'blocked_by', p.id FROM entries c, entries p
              WHERE c.number = 2 AND p.number = 1;",
        );
        let run = s1(&env, &["entry", "edit", "e2", "--append", "More detail."]);
        assert_eq!(run.code, 0, "{}", run.stdout);
    }
}
