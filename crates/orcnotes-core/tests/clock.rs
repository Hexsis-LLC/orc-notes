use orcnotes_core::clock;
use time::OffsetDateTime;
use time::macros::datetime;

mod given_a_stored_time {
    use super::*;

    const AT: &str = "2026-11-29T10:00:00.000Z";

    fn now_plus(seconds: i64) -> OffsetDateTime {
        datetime!(2026-11-29 10:00:00 UTC) + time::Duration::seconds(seconds)
    }

    #[test]
    fn when_its_age_is_read_45_seconds_later_then_it_is_in_seconds() {
        assert_eq!(clock::age_at(AT, now_plus(45)), "45s ago");
    }

    #[test]
    fn when_its_age_is_read_3_minutes_later_then_it_is_in_minutes() {
        assert_eq!(clock::age_at(AT, now_plus(3 * 60 + 59)), "3m ago");
    }

    #[test]
    fn when_its_age_is_read_2_hours_later_then_it_is_in_hours() {
        assert_eq!(clock::age_at(AT, now_plus(2 * 3_600 + 5)), "2h ago");
    }

    #[test]
    fn when_its_age_is_read_4_days_later_then_it_is_in_days() {
        assert_eq!(clock::age_at(AT, now_plus(4 * 86_400 + 7_200)), "4d ago");
    }

    #[test]
    fn when_its_age_is_read_before_it_then_it_is_0_seconds() {
        assert_eq!(clock::age_at(AT, now_plus(-30)), "0s ago");
    }
}

/// A span in seconds, how much time it is when it's left, and how old it is
/// when it has gone by, at and around each unit's edges (`agent-paper-cuts`
/// FR-043). Time left rounds to the nearest unit, halves up, and moves to
/// the next unit when it reaches one of it; an age rounds down.
const EDGES: [(i64, &str, &str); 26] = [
    (0, "0s", "0s"),
    (1, "1s", "1s"),
    (59, "59s", "59s"),
    (MINUTE, "1m", "1m"),
    (MINUTE + 29, "1m", "1m"),
    (MINUTE + 30, "2m", "1m"),
    (2 * MINUTE - 1, "2m", "1m"),
    (30 * MINUTE - 1, "30m", "29m"),
    (59 * MINUTE + 29, "59m", "59m"),
    (59 * MINUTE + 30, "1h", "59m"),
    (HOUR - 1, "1h", "59m"),
    (HOUR, "1h", "1h"),
    (HOUR + 30 * MINUTE - 1, "1h", "1h"),
    (HOUR + 30 * MINUTE, "2h", "1h"),
    (2 * HOUR - 1, "2h", "1h"),
    (23 * HOUR + 30 * MINUTE - 1, "23h", "23h"),
    (23 * HOUR + 30 * MINUTE, "1d", "23h"),
    (DAY - 1, "1d", "23h"),
    (DAY, "1d", "1d"),
    (DAY + 12 * HOUR - 1, "1d", "1d"),
    (DAY + 12 * HOUR, "2d", "1d"),
    (2 * DAY - 1, "2d", "1d"),
    (2 * DAY, "2d", "2d"),
    (30 * DAY - 1, "30d", "29d"),
    (400 * DAY, "400d", "400d"),
    (-5, "0s", "0s"),
];

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

mod given_a_span_at_the_edges_of_each_unit {
    use super::*;

    #[test]
    fn when_it_is_time_left_then_it_rounds_to_the_nearest_unit() {
        let wrong: Vec<_> = EDGES
            .iter()
            .map(|(seconds, left, _)| (*seconds, clock::time_left(*seconds), *left))
            .filter(|(_, got, left)| got != left)
            .collect();
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn when_it_is_an_age_then_it_rounds_down() {
        let wrong: Vec<_> = EDGES
            .iter()
            .map(|(seconds, _, age)| (*seconds, clock::span(*seconds), *age))
            .filter(|(_, got, age)| got != age)
            .collect();
        assert!(wrong.is_empty(), "{wrong:?}");
    }
}

/// Whether a time has come goes by the exact time, not by the text.
mod given_a_time_half_a_second_ahead {
    use super::*;

    const AT: &str = "2026-11-29T10:00:00.500Z";

    #[test]
    fn when_the_time_until_it_is_read_then_it_is_still_ahead() {
        assert!(clock::until_at(AT, datetime!(2026-11-29 10:00:00 UTC)).is_some());
    }

    #[test]
    fn when_the_time_until_it_is_read_as_it_comes_then_there_is_none() {
        assert_eq!(
            clock::until_at(AT, datetime!(2026-11-29 10:00:00.5 UTC)),
            None
        );
    }
}

mod given_text_that_is_not_a_time {
    use super::*;

    #[test]
    fn when_its_age_is_read_then_the_text_comes_back_unchanged() {
        assert_eq!(
            clock::age_at("never", datetime!(2026-11-29 10:00:00 UTC)),
            "never"
        );
    }
}
