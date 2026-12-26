//! What reads say once old log lines and settled checkpoints are removed
//! (prune-old-work FR-019, AC-012): when some may be gone, and only where a
//! read reaches back that far.

mod support;

use serde_json::Value;
use support::Env;
use support::linked::{link, linked};
use support::machines::{Machine, reports};
use support::old_log::{DAY, is_30_days_ago, remove_due, write_log, write_old_log};
use support::sync_service::SyncService;

/// What a text says of lines that may be gone.
const LINES: &str = "A line goes after 30 days, once a retro has followed it.";
/// What a text says of checkpoints that may be gone.
const CHECKPOINTS: &str = "may have been removed";

mod given_a_session_whose_old_lines_and_checkpoints_are_removed {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        write_old_log(&env);
        remove_due(&env);
        env
    }

    fn assert_says_from_when(args: &[&str]) {
        let read = setup().json(args);
        assert!(is_30_days_ago(&read["data"]["removed_before"]), "{read}");
    }

    fn assert_adds_nothing(args: &[&str]) {
        super::assert_adds_nothing(&setup(), args);
    }

    fn assert_text_says(args: &[&str], said: &str) {
        let text = setup().ok(args).stdout;
        assert!(text.contains(said), "{text}");
    }

    #[test]
    fn when_the_log_is_read_then_it_gives_the_time() {
        assert_says_from_when(&["log"]);
    }

    #[test]
    fn when_the_log_is_read_then_its_text_says_so() {
        assert_text_says(&["log"], LINES);
    }

    #[test]
    fn when_the_log_is_read_from_before_then_then_it_gives_the_time() {
        assert_says_from_when(&["log", "--since", "35d"]);
    }

    #[test]
    fn when_the_log_is_read_from_after_then_then_it_adds_nothing() {
        assert_adds_nothing(&["log", "--since", "25d"]);
    }

    #[test]
    fn when_the_log_leaves_out_lines_it_still_has_then_it_adds_nothing() {
        assert_adds_nothing(&["log", "--limit", "1"]);
    }

    #[test]
    fn when_a_log_with_no_line_left_is_read_then_its_text_says_so() {
        let env = setup();
        env.sql("UPDATE log_lines SET written_at = '2026-01-01T00:00:00.000Z'");
        remove_due(&env);

        let text = env.ok(&["log"]).stdout;

        assert!(text.contains(LINES), "{text}");
    }

    #[test]
    fn when_the_session_is_shown_then_it_gives_the_time() {
        assert_says_from_when(&["session", "show", "s1"]);
    }

    #[test]
    fn when_the_session_is_shown_then_its_text_says_so() {
        assert_text_says(&["session", "show", "s1"], LINES);
    }

    #[test]
    fn when_the_session_is_shown_with_as_many_lines_as_it_lists_then_it_adds_nothing() {
        let env = setup();
        for line in 0..8 {
            env.write(&["log", "add", "--no-promise", &format!("line {line}")]);
        }
        super::assert_adds_nothing(&env, &["session", "show", "s1"]);
    }

    #[test]
    fn when_the_session_is_resumed_then_it_gives_the_time() {
        assert_says_from_when(&["session", "resume", "s1", "--harness", "claude-code"]);
    }

    #[test]
    fn when_a_retro_from_before_then_is_read_then_it_gives_the_time() {
        assert_says_from_when(&["--session", "s1", "retro", "--since", "35d"]);
    }

    #[test]
    fn when_a_retro_from_before_then_is_read_then_its_text_says_so() {
        assert_text_says(&["--session", "s1", "retro", "--since", "35d"], CHECKPOINTS);
    }

    #[test]
    fn when_a_retro_from_after_then_is_read_then_it_adds_nothing() {
        assert_adds_nothing(&["--session", "s1", "retro", "--since", "25d"]);
    }

    #[test]
    fn when_a_retro_is_read_from_the_last_one_then_it_adds_nothing() {
        assert_adds_nothing(&["--session", "s1", "retro"]);
    }

    #[test]
    fn when_the_changes_from_before_then_are_read_then_they_give_the_time() {
        assert_says_from_when(&["changes", "--since", "35d"]);
    }

    #[test]
    fn when_the_changes_from_before_then_are_read_then_their_text_says_so() {
        assert_text_says(&["changes", "--since", "35d"], CHECKPOINTS);
    }

    #[test]
    fn when_the_changes_from_after_then_are_read_then_they_add_nothing() {
        assert_adds_nothing(&["changes", "--since", "25d"]);
    }

    #[test]
    fn when_a_removed_checkpoint_is_shown_then_the_refusal_says_it_was_removed() {
        let refused = setup().json(&["--session", "s1", "checkpoint", "show", "c2"]);
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(message.contains("c2 was removed"), "{message}");
    }

    #[test]
    fn when_a_checkpoint_it_never_had_is_shown_then_the_refusal_says_it_has_none() {
        let refused = setup().json(&["--session", "s1", "checkpoint", "show", "c4"]);
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(message.contains("has no checkpoint c4"), "{message}");
    }

    #[test]
    fn when_an_item_of_a_removed_checkpoint_is_settled_then_the_refusal_says_it_was_removed() {
        let settle = ["checkpoint", "settle", "c2.1", "--outcome", "no-promise"];
        let refused = setup().json(&[&["--session", "s1"], &settle[..]].concat());
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(message.contains("c2.1 was removed"), "{message}");
    }

    #[test]
    fn when_the_checkpoints_are_listed_then_it_says_how_many_are_gone() {
        let listed = setup().json(&["--session", "s1", "checkpoint", "list"]);
        assert_eq!(listed["data"]["removed"], 2);
    }

    #[test]
    fn when_the_checkpoints_are_listed_then_the_text_says_how_many_are_gone() {
        assert_text_says(
            &["--session", "s1", "checkpoint", "list"],
            "2 earlier checkpoints were removed",
        );
    }

    /// The time doesn't move on with the days after it's closed.
    #[test]
    fn when_the_session_was_closed_10_days_ago_then_the_time_is_30_days_before_that() {
        let env = setup();
        env.sql(&format!(
            "UPDATE sessions SET closed_at = '{}'",
            orcnotes_core::clock::seconds_ago(10 * DAY)
        ));

        let read = env.json(&["log"]);

        let time = read["data"]["removed_before"].as_str().unwrap();
        let days = orcnotes_core::clock::seconds_since(time).unwrap() / DAY;
        assert_eq!(days, 40);
    }
}

mod given_an_old_checkpoint_that_keeps_only_an_item_about_an_unfinished_entry {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        let add = ["entry", "add", "Ship it", "--workflow", "work"];
        env.write(&[&add[..], &["--status", "todo"]].concat());
        write_old_log(&env);
        env.sql(
            "INSERT INTO checkpoint_items
                 (checkpoint_id, number, kind, entry_id, outcome, settled_at)
             SELECT c.id, 9, 'overdue', e.id, 'still-current', c.settled_at
               FROM checkpoints c, entries e WHERE c.number = 2",
        );
        remove_due(&env);
        env
    }

    #[test]
    fn when_it_is_shown_then_it_says_that_items_were_removed() {
        let shown = setup().json(&["--session", "s1", "checkpoint", "show", "c2"]);
        assert_eq!(shown["data"]["checkpoint"]["items_removed"], true);
    }

    #[test]
    fn when_it_is_shown_then_the_text_says_that_items_were_removed() {
        let shown = setup().ok(&["--session", "s1", "checkpoint", "show", "c2"]);
        assert!(
            shown.stdout.contains("Its other items were removed."),
            "{shown:?}"
        );
    }

    #[test]
    fn when_a_removed_item_of_it_is_settled_then_the_refusal_says_it_was_removed() {
        let settle = ["checkpoint", "settle", "c2.1", "--outcome", "no-promise"];
        let refused = setup().json(&[&["--session", "s1"], &settle[..]].concat());
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(message.contains("c2.1 was removed"), "{message}");
    }
}

mod given_another_machine_whose_old_lines_and_checkpoints_are_removed {
    use super::*;

    /// The mac, which removed them and sent what stays, and a machine that
    /// received it.
    fn setup() -> (SyncService, Machine) {
        let service = SyncService::start();
        let mac = Machine::working(&service, "mac");
        let other = Machine::reading(&service, "box");
        remove_on(&service, &mac, &other);
        (service, other)
    }

    fn read(args: &[&str]) -> Value {
        let (_service, other) = setup();
        let of_the_mac = ["--workspace", "repo", "--machine", "mac"];
        other.env.json(&[&of_the_mac[..], args].concat())
    }

    fn assert_says_from_when(args: &[&str]) {
        let read = read(args);
        assert!(is_30_days_ago(&read["data"]["removed_before"]), "{read}");
    }

    #[test]
    fn when_its_log_is_read_then_it_gives_the_time() {
        assert_says_from_when(&["log"]);
    }

    #[test]
    fn when_its_session_is_shown_then_it_gives_the_time() {
        assert_says_from_when(&["session", "show", "s1"]);
    }

    #[test]
    fn when_a_retro_of_its_session_is_read_then_it_gives_the_time() {
        assert_says_from_when(&["--session", "s1", "retro", "--since", "35d"]);
    }

    #[test]
    fn when_its_changes_are_read_then_they_give_the_time() {
        assert_says_from_when(&["changes", "--since", "35d"]);
    }

    #[test]
    fn when_its_removed_checkpoint_is_shown_then_the_refusal_says_it_was_removed() {
        let refused = read(&["--session", "s1", "checkpoint", "show", "c2"]);
        let message = refused["error"]["message"].as_str().unwrap();
        assert!(message.contains("c2 was removed"), "{message}");
    }

    #[test]
    fn when_its_checkpoints_are_listed_then_it_says_how_many_are_gone() {
        let listed = read(&["--session", "s1", "checkpoint", "list"]);
        assert_eq!(listed["data"]["removed"], 2);
    }
}

mod given_a_linked_project_with_a_part_that_removed_old_lines_and_checkpoints {
    use super::*;

    /// A machine with new work only, linked to the mac, which removed some.
    fn setup() -> (SyncService, Machine) {
        let service = SyncService::start();
        let mac = Machine::working(&service, "mac");
        let here = Machine::working(&service, "box");
        remove_on(&service, &mac, &here);
        linked(&here.env);
        (service, here)
    }

    fn assert_says_from_when(args: &[&str]) {
        let (_service, here) = setup();
        let read = here.env.json(args);
        assert!(is_30_days_ago(&read["data"]["removed_before"]), "{read}");
    }

    #[test]
    fn when_the_log_is_read_then_it_gives_the_time() {
        assert_says_from_when(&["log"]);
    }

    #[test]
    fn when_the_log_leaves_out_lines_it_still_has_then_it_adds_nothing() {
        let (_service, here) = setup();
        here.env
            .write(&["log", "add", "--no-promise", "a line here"]);
        assert_adds_nothing(&here.env, &["log", "--limit", "2"]);
    }

    #[test]
    fn when_the_log_is_read_on_the_machine_that_removed_them_then_it_gives_the_time() {
        let service = SyncService::start();
        let here = Machine::working(&service, "box");
        let mac = Machine::working(&service, "mac");
        mac.sync();
        remove_on(&service, &here, &mac);
        linked(&here.env);

        let read = here.env.json(&["log"]);

        assert!(is_30_days_ago(&read["data"]["removed_before"]), "{read}");
    }

    #[test]
    fn when_the_changes_are_read_then_they_give_the_time() {
        assert_says_from_when(&["changes", "--since", "35d"]);
    }

    /// The box changed nothing in that time, so only the mac's part says it.
    #[test]
    fn when_the_changes_from_after_then_are_read_then_they_add_nothing() {
        let (_service, here) = setup();
        assert_adds_nothing(&here.env, &["changes", "--since", "25d"]);
    }
}

/// `link` asks for the user's words when both machines have written work.
#[test]
fn given_a_workspace_left_with_only_a_retro_when_it_is_linked_then_it_still_counts_as_work() {
    let service = SyncService::start();
    let mac = Machine::working(&service, "mac");
    let here = Machine::working(&service, "box");
    here.env
        .write(&["retro", "record", "--summary", "Learned."]);
    here.env
        .sql("DELETE FROM checkpoint_items; DELETE FROM entry_versions; DELETE FROM entries;");
    mac.sync();
    here.sync();

    let refused = link(&here.env, &["repo"], &[]);

    let message = refused["error"]["message"].as_str().unwrap();
    assert!(message.contains("hold work"), "{message}");
}

/// AC-012's other half: a read says nothing new until something may be gone.
mod given_a_session_that_cant_have_lost_any {
    use super::*;

    /// Every read that says so of a session that can have.
    const READS: [&[&str]; 7] = [
        &["log"],
        &["log", "--since", "90d"],
        &["session", "show", "s1"],
        &["session", "resume", "s1", "--harness", "claude-code"],
        &["--session", "s1", "retro", "--since", "90d"],
        &["changes", "--since", "90d"],
        &["--session", "s1", "checkpoint", "list"],
    ];

    fn assert_none_adds_anything(env: &Env) {
        for read in READS {
            assert_adds_nothing(env, read);
        }
    }

    #[test]
    fn when_it_started_today_and_has_a_retro_then_no_read_adds_anything() {
        let env = Env::with_session();
        write_log(&env);
        assert_none_adds_anything(&env);
    }

    #[test]
    fn when_it_never_had_a_retro_then_no_read_adds_anything() {
        let env = Env::with_session();
        write_old_log(&env);
        env.sql("DELETE FROM retros");
        assert_none_adds_anything(&env);
    }

    #[test]
    fn when_it_was_closed_within_30_days_of_its_start_then_no_read_adds_anything() {
        let env = Env::with_session();
        write_old_log(&env);
        env.sql(&format!(
            "UPDATE sessions SET closed_at = '{}'",
            orcnotes_core::clock::seconds_ago(25 * DAY)
        ));
        for read in [READS[0], READS[1], READS[2], READS[5]] {
            assert_adds_nothing(&env, read);
        }
    }

    #[test]
    fn when_one_of_its_checkpoints_is_shown_then_it_says_nothing_of_removed_items() {
        let env = Env::with_session();
        write_log(&env);
        let shown = env.json(&["--session", "s1", "checkpoint", "show", "c2"]);
        assert_eq!(shown["data"]["checkpoint"].get("items_removed"), None);
    }
}

/// The `mac` gets the old log, which `other` receives, and then the mac's
/// next sync removes what is due and `other` receives that.
fn remove_on(service: &SyncService, mac: &Machine, other: &Machine) {
    write_old_log(&mac.env);
    other.sync();
    reports(service, "0.10.0");
    mac.sync();
    other.sync();
}

/// `env`'s read `args` succeeds, and neither its JSON nor its text says that
/// anything may be gone.
fn assert_adds_nothing(env: &Env, args: &[&str]) {
    let read = env.json(args);
    assert_eq!(read["ok"], true, "{read}");
    let said = ["removed_before", "removed"].map(|field| read["data"].get(field));
    assert_eq!(said, [None::<&Value>; 2], "{args:?}: {read}");
    let text = env.ok(args).stdout;
    assert!(!text.contains("removed"), "{args:?}: {text}");
}
