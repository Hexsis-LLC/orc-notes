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

    /// With `more` new lines beside the two that stayed.
    fn with_new_lines(more: usize) -> Env {
        let env = setup();
        for line in 0..more {
            env.write(&["log", "add", "--no-promise", &format!("line {line}")]);
        }
        env
    }

    #[test]
    fn when_the_session_is_shown_with_as_many_lines_as_it_lists_then_it_gives_the_time() {
        let read = with_new_lines(8).json(&["session", "show", "s1"]);
        assert!(is_30_days_ago(&read["data"]["removed_before"]), "{read}");
    }

    #[test]
    fn when_the_session_is_shown_without_a_line_it_still_has_then_it_adds_nothing() {
        super::assert_adds_nothing(&with_new_lines(9), &["session", "show", "s1"]);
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

/// So a list that leaves some out can still reach back past what went.
mod given_a_log_that_keeps_more_old_lines_than_a_list_shows {
    use super::*;

    /// `s1`, whose old line was removed, and the closed `s2`, which keeps its
    /// 60 lines from 45 days ago.
    fn beside_a_closed_session() -> Env {
        let env = Env::with_session();
        write_a_closed_session(&env);
        write_old_log(&env);
        remove_due(&env);
        env
    }

    /// `s1` alone, whose old lines counting toward an entry's drift stayed.
    fn of_one_session() -> Env {
        let env = Env::with_session();
        write_lines(&env, "s1", 12);
        write_old_log(&env);
        keep_for_an_entry(&env);
        remove_due(&env);
        env
    }

    fn assert_says_from_when(env: &Env, args: &[&str]) {
        let read = env.json(args);
        assert_ne!(read["data"]["omitted"], 0, "{read}");
        assert!(is_30_days_ago(&read["data"]["removed_before"]), "{read}");
    }

    #[test]
    fn when_the_log_is_read_then_it_gives_the_time() {
        assert_says_from_when(&beside_a_closed_session(), &["log"]);
    }

    #[test]
    fn when_the_log_is_read_then_its_text_says_so() {
        let text = beside_a_closed_session().ok(&["log"]).stdout;
        assert!(text.contains(LINES), "{text}");
    }

    #[test]
    fn when_the_log_is_read_from_before_then_then_it_gives_the_time() {
        assert_says_from_when(&beside_a_closed_session(), &["log", "--since", "60d"]);
    }

    #[test]
    fn when_only_new_lines_are_listed_then_it_adds_nothing() {
        assert_adds_nothing(&beside_a_closed_session(), &["log", "--limit", "1"]);
    }

    #[test]
    fn when_the_log_of_one_session_is_read_then_it_gives_the_time() {
        let log = ["--session", "s1", "log", "--limit", "10"];
        assert_says_from_when(&of_one_session(), &log);
    }

    #[test]
    fn when_the_session_is_shown_then_it_gives_the_time() {
        let read = of_one_session().json(&["session", "show", "s1"]);
        assert!(is_30_days_ago(&read["data"]["removed_before"]), "{read}");
    }

    #[test]
    fn when_the_session_is_shown_then_its_text_says_so() {
        let text = of_one_session().ok(&["session", "show", "s1"]).stdout;
        assert!(text.contains(LINES), "{text}");
    }
}

mod given_an_old_checkpoint_that_keeps_only_an_item_about_an_unfinished_entry {
    use super::*;

    fn setup() -> Env {
        let env = Env::with_session();
        let add = ["entry", "add", "Ship it", "--workflow", "work"];
        env.write(&[&add[..], &["--status", "todo"]].concat());
        write_old_log(&env);
        ask_about_the_entry(&env);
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

    /// Of the two checkpoints that stay, c2 lost its other items.
    fn listed(number: usize) -> Value {
        let mut listed = setup().json(&["--session", "s1", "checkpoint", "list"]);
        let checkpoint = listed["data"]["checkpoints"][number - 2].take();
        assert_eq!(checkpoint["id"], format!("c{number}"));
        checkpoint
    }

    #[test]
    fn when_the_checkpoints_are_listed_then_it_says_that_items_were_removed() {
        assert_eq!(listed(2)["items_removed"], true);
    }

    #[test]
    fn when_the_checkpoints_are_listed_then_one_with_all_its_items_says_nothing_of_them() {
        assert_eq!(listed(3).get("items_removed"), None);
    }

    #[test]
    fn when_the_checkpoints_are_listed_then_only_its_line_says_that_items_were_removed() {
        let text = setup()
            .ok(&["--session", "s1", "checkpoint", "list"])
            .stdout;
        let said: Vec<_> = text
            .lines()
            .filter(|line| line.contains("some items removed"))
            .map(|line| line.split_whitespace().next().unwrap())
            .collect();
        assert_eq!(said, ["c2"], "{text}");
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

/// A list of changes goes by when they arrived, so one from an hour ago can
/// hold a checkpoint settled long before.
mod given_a_machine_that_joined_today_and_received_an_old_checkpoint_partly_kept {
    use super::*;

    fn changes(since: &str) -> Value {
        let service = SyncService::start();
        let mac = Machine::working(&service, "mac");
        let other = Machine::reading(&service, "box");
        write_old_log(&mac.env);
        ask_about_the_entry(&mac.env);
        mac.sync();
        other.sync();
        reports(&service, "0.10.0");
        mac.sync();
        let new = Machine::reading(&service, "new");
        new.sync();
        let of_the_mac = ["--workspace", "repo", "--machine", "mac"];
        let changes = ["changes", "--since", since];
        new.env.json(&[&of_the_mac[..], &changes].concat())
    }

    #[test]
    fn when_the_changes_of_the_last_hour_are_read_then_they_give_the_time() {
        let read = changes("1h");
        assert!(is_30_days_ago(&read["data"]["removed_before"]), "{read}");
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

    /// The box's own lines are the old ones, and only the mac lost any.
    #[test]
    fn when_the_log_leaves_out_lines_and_reaches_back_past_then_then_it_gives_the_time() {
        let (_service, here) = setup();
        write_a_closed_session(&here.env);

        let read = here.env.json(&["log"]);

        assert_ne!(read["data"]["omitted"], 0, "{read}");
        assert!(is_30_days_ago(&read["data"]["removed_before"]), "{read}");
    }

    /// The mac's own part of the list does.
    #[test]
    fn when_only_lines_cut_from_the_joined_list_reach_back_past_then_then_it_adds_nothing() {
        let service = SyncService::start();
        let mac = Machine::working(&service, "mac");
        let here = Machine::working(&service, "box");
        write_lines(&mac.env, "s1", 1);
        write_old_log(&mac.env);
        keep_for_an_entry(&mac.env);
        mac.sync();
        here.sync();
        reports(&service, "0.10.0");
        mac.sync();
        here.sync();
        linked(&here.env);
        here.env
            .write(&["log", "add", "--no-promise", "a line here"]);

        assert_adds_nothing(&here.env, &["log", "--limit", "3"]);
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

/// Gives `session` `count` lines that promise nothing.
fn write_lines(env: &Env, session: &str, count: usize) {
    env.sql(&format!(
        "WITH RECURSIVE n(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM n WHERE n < {count})
         INSERT INTO log_lines (session_id, text, written_at, no_promise)
         SELECT s.id, 'a line that stays', '{}', 1 FROM n, sessions s WHERE s.name = '{session}'",
        orcnotes_core::clock::now()
    ));
}

/// Adds the session `s2`, closed yesterday, with 60 lines from 45 days ago.
/// It never had a retro, so it lost none.
fn write_a_closed_session(env: &Env) {
    env.sql(&format!(
        "INSERT INTO sessions (workspace_id, name, harness, created_at, last_activity_at, closed_at)
         SELECT workspace_id, 's2', harness, '{0}', '{1}', '{1}' FROM sessions WHERE name = 's1'",
        orcnotes_core::clock::seconds_ago(46 * DAY),
        orcnotes_core::clock::seconds_ago(DAY),
    ));
    write_lines(env, "s2", 60);
    make_them_old(env);
}

/// Makes the lines of [`write_lines`] 45 days old.
fn make_them_old(env: &Env) {
    env.sql(&format!(
        "UPDATE log_lines SET written_at = '{}' WHERE text = 'a line that stays'",
        orcnotes_core::clock::seconds_ago(45 * DAY)
    ));
}

/// Makes the lines of [`write_lines`] old, and count toward the drift of an
/// unfinished entry, which keeps them.
fn keep_for_an_entry(env: &Env) {
    let add = ["entry", "add", "Ship it", "--workflow", "work"];
    let next = ["--next-step", "Go on.", "--next-by", "agent"];
    env.write(&[&add[..], &["--status", "todo"], &next].concat());
    make_them_old(env);
    env.sql(
        "UPDATE entries SET next_step_log_mark = NULL WHERE title = 'Ship it';
         INSERT INTO log_line_entries (log_line_id, entry_id)
         SELECT l.id, e.id FROM log_lines l, entries e
          WHERE l.text = 'a line that stays' AND e.id = (SELECT MAX(id) FROM entries)",
    );
}

/// Has c2, which goes, ask about the unfinished `e1` too, which keeps it with
/// that item.
fn ask_about_the_entry(env: &Env) {
    env.sql(
        "INSERT INTO checkpoint_items (checkpoint_id, number, kind, entry_id, outcome, settled_at)
         SELECT c.id, 9, 'overdue', e.id, 'still-current', c.settled_at
           FROM checkpoints c, entries e WHERE c.number = 2 AND e.number = 1",
    );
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
