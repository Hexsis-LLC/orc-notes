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

mod given_a_stamp_given_after_this_machines_clock {
    use super::*;

    /// Far past any clock a test runs at.
    const AHEAD: &str = "2999-01-01T00:00:00.000Z";

    #[test]
    fn when_the_next_stamp_is_given_then_it_is_a_millisecond_later() {
        assert_eq!(clock::stamp_after(Some(AHEAD)), "2999-01-01T00:00:00.001Z");
    }
}

mod given_a_stamp_given_before_this_machines_clock {
    use super::*;

    const BEHIND: &str = "2020-01-01T00:00:00.000Z";

    #[test]
    fn when_the_next_stamp_is_given_then_it_is_this_machines_clock() {
        let before = clock::system_now();

        let stamp = clock::stamp_after(Some(BEHIND));

        assert!(stamp >= before && stamp <= clock::system_now(), "{stamp}");
    }
}
