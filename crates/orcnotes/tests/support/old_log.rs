//! A session whose old log lines and settled checkpoints are due to be
//! removed (prune-old-work FR-014).

use super::Env;
use orcnotes_core::clock::seconds_ago;
use orcnotes_core::{Store, removal};
use serde_json::Value;

pub const DAY: i64 = 86_400;

/// How long ago what is due was written.
const OLD: i64 = 40 * DAY;

/// Gives `env`'s session `s1`, started 50 days ago, a log of three lines:
/// `zebra line`, 40 days old, and two new ones. Its checkpoints c1 and c2,
/// which asked about the old line, are as old, c3 is new, and a retro
/// follows them all. So a removal takes the old line, c1 and c2.
pub fn write_old_log(env: &Env) {
    write_log(env);
    age_log(env);
}

/// Makes each `zebra` line in the log [`write_log`] left, and its first two
/// checkpoints, 40 days old.
pub fn age_log(env: &Env) {
    let (started, old) = (seconds_ago(50 * DAY), seconds_ago(OLD));
    env.sql(&format!(
        "UPDATE sessions SET created_at = '{started}' WHERE name = 's1';
         UPDATE log_lines SET written_at = '{old}' WHERE text LIKE 'zebra%';
         UPDATE checkpoints SET opened_at = '{old}', settled_at = '{old}' WHERE number < 3;
         UPDATE checkpoint_items SET settled_at = '{old}'
          WHERE checkpoint_id IN (SELECT id FROM checkpoints WHERE number < 3);"
    ));
}

/// [`write_old_log`]'s session with everything in it from today.
pub fn write_log(env: &Env) {
    env.write(&["log", "add", "zebra line"]);
    settle_a_checkpoint(env, 2);
    env.write(&["log", "add", "--no-promise", "a new line"]);
    env.write(&["log", "add", "--no-promise", "another new line"]);
    settle_a_checkpoint(env, 3);
    env.write(&["retro", "record", "--summary", "Learned."]);
}

/// Opens the checkpoint `c<number>` and settles each of its items.
pub fn settle_a_checkpoint(env: &Env, number: i64) {
    let opened = env.write(&["checkpoint", "run"]);
    let checkpoint = &opened["data"]["checkpoint"];
    assert_eq!(checkpoint["id"], format!("c{number}"));
    for item in checkpoint["items"].as_array().unwrap() {
        let id = item["id"].as_str().unwrap();
        let settle = ["checkpoint", "settle", id, "--outcome"];
        let outcome: &[&str] = match item["kind"].as_str().unwrap() {
            "log_line" => &["no-promise", "--note", "zebra note"],
            _ => &["none"],
        };
        env.write(&[&settle[..], outcome].concat());
    }
}

/// Removes what is due from `env`'s own database.
pub fn remove_due(env: &Env) {
    Store::open(&env.data)
        .unwrap()
        .write(removal::remove_due)
        .unwrap();
}

/// Whether `time` is 30 days ago, give or take a minute.
pub fn is_30_days_ago(time: &Value) -> bool {
    time.as_str().is_some_and(|time| {
        let near = |secs: i64| seconds_ago(30 * DAY + secs);
        near(60).as_str() < time && time <= near(0).as_str()
    })
}
