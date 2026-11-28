//! The CLI refuses each finish check with exit 1 and its error code
//! (spec FR-020).

mod support;

use support::{Env, Run};

/// Session s1 with e1 "ship" and e2 "review", both in `work`/`doing`.
fn setup() -> Env {
    let env = Env::with_session();
    for title in ["ship", "review"] {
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

/// Runs a write as s1 with `--json`, whatever its outcome.
fn attempt(env: &Env, args: &[&str]) -> Run {
    let mut all = vec!["--json", "--session", "s1"];
    all.extend_from_slice(args);
    env.run(&all)
}

/// The exit code and the envelope's error code.
fn refusal(run: &Run) -> (i32, String) {
    (
        run.code,
        run.json()["error"]["code"]
            .as_str()
            .unwrap_or("")
            .to_owned(),
    )
}

mod given_an_entry_blocked_by_an_unfinished_entry {
    use super::*;

    #[test]
    fn when_it_moves_to_done_then_it_exits_1_as_blocked() {
        let env = setup();
        env.write(&["entry", "link", "e1", "--blocked-by", "e2"]);

        let run = attempt(&env, &["entry", "status", "e1", "done"]);

        assert_eq!(refusal(&run), (1, "ENTRY_BLOCKED".to_owned()));
    }
}

mod given_an_entry_with_an_unfinished_child {
    use super::*;

    #[test]
    fn when_it_moves_to_dropped_then_it_exits_1_as_having_unfinished_children() {
        let env = setup();
        env.write(&["entry", "link", "e2", "--part-of", "e1"]);

        let run = attempt(&env, &["entry", "status", "e1", "dropped"]);

        assert_eq!(
            refusal(&run),
            (1, "ENTRY_HAS_UNFINISHED_CHILDREN".to_owned())
        );
    }
}
