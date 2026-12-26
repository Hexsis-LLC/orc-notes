//! Fetching what the service holds after a `seq`, a page at a time, in
//! pages small enough to arrive and to hold in memory.

use crate::{ANSWER_BYTES, Arrived, Client, Cut, Failure, INTERACTIVE, LARGEST_OPERATION, Relayed};
use std::time::{Duration, Instant};

/// The most operations one page holds, as the service gives.
pub const PAGE: usize = 500;

/// How many operations a page asks for once one of [`PAGE`] was too large.
/// Whatever their size, their answer is within [`ANSWER_BYTES`], which is
/// made to hold them: 500 of the largest are over 125 MiB, too much to hold
/// in memory and to fetch in one request's time.
pub const SMALL_PAGE: usize = 30;

/// How many operations a command's first page asks for. A command has at
/// most 1.5 seconds for the network and keeps only whole pages, so a page too
/// large for its line would never arrive, at this command or the next. Four
/// parts of a full copy arrive in time at 10 Mbit/s, and the pages grow from
/// there.
const FIRST_IN_A_COMMAND: usize = 4;

/// How much larger each page is than the one before it, while that leaves
/// it well within [`ANSWER_BYTES`] and the client's time limit.
const GROWTH: usize = 4;

/// One page: the operations as the service relays them, and whether the
/// service holds none after them.
#[derive(Debug, Clone)]
pub struct Fetched {
    pub ops: Vec<serde_json::Value>,
    pub last: bool,
}

/// The pages of one catch-up, which remembers how large a page it may ask
/// for: [`PAGE`] at first, or a few in a command, fewer once an answer is too
/// large, or too slow on a client that waits as long as [`INTERACTIVE`], and
/// more again as the answers allow.
#[derive(Debug)]
pub struct Pages {
    size: usize,
}

impl Default for Pages {
    fn default() -> Pages {
        Pages { size: PAGE }
    }
}

impl Pages {
    /// The pages of a catch-up within a command's network budget.
    pub fn in_a_command() -> Pages {
        Pages {
            size: FIRST_IN_A_COMMAND,
        }
    }

    /// Asks `client` for the page after `after`. `None` when its answer was
    /// too large or too slow: the caller asks again, with a client whose
    /// time limit is right for one more request, and gets fewer.
    pub fn next(
        &mut self,
        client: &Client,
        machine_token: &str,
        after: i64,
    ) -> Result<Option<Fetched>, Failure> {
        let started = Instant::now();
        let asked = self.size;
        let answer: Relayed = match client.ops_after(machine_token, after, asked) {
            Ok(answer) => answer,
            Err(cut) => {
                let patient = client.timeouts.whole >= INTERACTIVE.whole;
                let fewer = if asked > SMALL_PAGE { SMALL_PAGE } else { 1 };
                return match cut {
                    Cut::TooLarge | Cut::TooSlow(_) if asked == 1 => Err(cut.into()),
                    Cut::TooSlow(failure) if !patient => Err(failure),
                    Cut::TooLarge | Cut::TooSlow(_) => {
                        self.size = fewer;
                        Ok(None)
                    }
                    Cut::Failed(failure) => Err(failure),
                };
            }
        };
        let took = started.elapsed();
        self.size = size_after(asked, &answer.arrived, took, client.timeouts.whole);
        Ok(Some(Fetched {
            last: answer.caught.ops.len() < asked,
            ops: answer.caught.ops,
        }))
    }
}

/// How many operations to ask for after a page of `asked` that arrived as
/// `arrived` says, and took `took` in all of the `whole` its client had:
/// [`GROWTH`] times as many, when a page that large would fit in an answer
/// and in what's left of the time.
fn size_after(asked: usize, arrived: &Arrived, took: Duration, whole: Duration) -> usize {
    // Only the answer's arrival takes longer for a larger page: connecting
    // and the wait for it to begin don't.
    let larger = took + arrived.took.saturating_mul(GROWTH as u32 - 1);
    if arrived.bytes.saturating_mul(GROWTH) <= ANSWER_BYTES && larger <= whole.saturating_sub(took)
    {
        asked.saturating_mul(GROWTH).min(PAGE)
    } else {
        asked
    }
}

// A small page of the largest operations fits.
const _: () = assert!(SMALL_PAGE * LARGEST_OPERATION < ANSWER_BYTES);

#[cfg(test)]
mod tests {
    use super::*;

    /// The client waits up to 10 seconds, so a slow machine has time to spare.
    mod given_a_service_that_answers_at_once {
        use super::*;

        #[test]
        fn when_a_command_fetches_its_first_page_then_the_next_asks_for_four_times_as_many() {
            let url = crate::tests::serves_a_page(Duration::ZERO);
            let mut pages = Pages::in_a_command();

            let page = pages.next(&Client::new(&url, INTERACTIVE), "token", 0);

            assert_eq!(pages.size, 16, "{page:?}");
        }
    }

    /// What a command has for the network.
    const WHOLE: Duration = Duration::from_millis(1500);

    /// The size after a page of 16 whose `bytes` arrived in `arriving`, and
    /// which took `took` in all.
    fn after_16(bytes: usize, arriving: Duration, took: Duration) -> usize {
        let arrived = Arrived {
            bytes,
            took: arriving,
        };
        size_after(16, &arrived, took, WHOLE)
    }

    /// 395 ms to connect and for the answer to begin, and 5 ms for it to
    /// arrive. Four times the 400 ms is more than the 1,100 ms left.
    mod given_a_page_that_mostly_waited {
        use super::*;

        #[test]
        fn when_the_next_is_sized_then_it_grows() {
            let size = after_16(8_000, Duration::from_millis(5), Duration::from_millis(400));
            assert_eq!(size, 64);
        }
    }

    /// 5 ms for the answer to begin, and 395 ms for it to arrive.
    mod given_a_page_that_mostly_arrived {
        use super::*;

        #[test]
        fn when_the_next_is_sized_then_it_stays_as_it_was() {
            let size = after_16(
                8_000,
                Duration::from_millis(395),
                Duration::from_millis(400),
            );
            assert_eq!(size, 16);
        }
    }

    /// 300 ms in all, which leaves 1,200 ms: the larger page takes the same
    /// 300 ms, and three times the arrival more.
    mod given_a_page_that_took_300_ms_of_a_commands_1_5_seconds {
        use super::*;

        const TOOK: Duration = Duration::from_millis(300);
        const JUST_FITS: Duration = Duration::from_millis(300);

        #[test]
        fn when_the_larger_page_just_fits_whats_left_then_it_grows() {
            assert_eq!(after_16(8_000, JUST_FITS, TOOK), 64);
        }

        #[test]
        fn when_the_larger_page_just_doesnt_fit_then_it_stays_as_it_was() {
            let over = JUST_FITS + Duration::from_nanos(1);
            assert_eq!(after_16(8_000, over, TOOK), 16);
        }
    }

    /// An answer that arrived at once, so only its size counts.
    mod given_an_answer_near_a_quarter_of_the_largest {
        use super::*;

        const QUARTER: usize = ANSWER_BYTES / GROWTH;

        #[test]
        fn when_four_times_it_fits_in_an_answer_then_the_next_grows() {
            assert_eq!(after_16(QUARTER, Duration::ZERO, Duration::ZERO), 64);
        }

        #[test]
        fn when_four_times_it_doesnt_then_the_next_stays_as_it_was() {
            assert_eq!(after_16(QUARTER + 1, Duration::ZERO, Duration::ZERO), 16);
        }
    }
}
