//! A checkpoint with an item of each kind that `checkpoint settle` or a
//! write settles.

use super::Env;

/// s1, whose first checkpoint is settled, with e1, its next step older than
/// that checkpoint, named by a line since it last changed, e2 with no next
/// step, the open fog item f1, and the line; then `checkpoint run` opens c2: c2.1 entry_not_updated for e1, c2.2
/// next_step_missing for e2, c2.3 open_fog for f1, c2.4 the line, and c2.5
/// the friction question.
pub fn open_c2() -> Env {
    let env = Env::with_session();
    env.write(&[
        "entry",
        "add",
        "Ship it",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    env.write(&[
        "entry",
        "add",
        "Plan it",
        "--workflow",
        "work",
        "--status",
        "todo",
    ]);
    env.write(&["fog", "add", "Which DB?"]);
    let minute_ago = orcnotes_core::clock::seconds_ago(60);
    env.sql(&format!(
        "UPDATE entries SET checked_at = '{minute_ago}', updated_at = '{minute_ago}',
                next_step_changed_at = '{minute_ago}' WHERE number = 1;
         UPDATE entries SET next_step = NULL, next_by = NULL WHERE number = 2;"
    ));
    env.write(&["log", "add", "Looked at e1", "--entry", "e1"]);
    let opened = env.write(&["checkpoint", "run"]);
    assert_eq!(opened["checkpoint"]["id"], "c2", "{opened}");
    env
}
