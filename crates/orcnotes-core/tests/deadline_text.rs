//! How far a deadline is reads as the nearest unit, and whether it's near or
//! passed goes by the exact time (`agent-paper-cuts` FR-043).

use orcnotes_core::deadline::{DeadlineState, relative};

const NOW: &str = "2026-11-29T10:00:00.000Z";
const TWO_DAYS: i64 = 2 * 86_400;

mod given_a_deadline_seconds_after_the_two_day_warning_begins {
    use super::*;

    const AT: &str = "2026-12-01T09:59:58.000Z";

    #[test]
    fn when_it_is_read_then_it_is_in_two_days() {
        assert_eq!(relative(AT, NOW), "in 2d");
    }

    #[test]
    fn when_its_state_is_read_then_it_is_near() {
        assert_eq!(
            DeadlineState::of(AT, None, TWO_DAYS, NOW),
            DeadlineState::Near
        );
    }
}

/// It reads "in 2d" too, though the warning hasn't begun.
mod given_a_deadline_seconds_before_the_two_day_warning_begins {
    use super::*;

    const AT: &str = "2026-12-01T10:00:02.000Z";

    #[test]
    fn when_it_is_read_then_it_is_in_two_days() {
        assert_eq!(relative(AT, NOW), "in 2d");
    }

    #[test]
    fn when_its_state_is_read_then_it_is_later() {
        assert_eq!(
            DeadlineState::of(AT, None, TWO_DAYS, NOW),
            DeadlineState::Later
        );
    }
}

mod given_a_deadline_half_a_second_ahead {
    use super::*;

    #[test]
    fn when_it_is_read_then_it_has_not_passed() {
        assert_eq!(relative("2026-11-29T10:00:00.400Z", NOW), "in 0s");
    }
}

mod given_a_deadline_that_passed_almost_two_days_ago {
    use super::*;

    #[test]
    fn when_it_is_read_then_its_age_rounds_down() {
        assert_eq!(relative("2026-11-27T10:00:02.000Z", NOW), "passed 1d ago");
    }
}
