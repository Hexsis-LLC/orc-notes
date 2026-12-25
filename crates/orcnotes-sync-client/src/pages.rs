//! Fetching what the service holds after a `seq`, a page at a time, in
//! pages small enough to arrive and to hold in memory.

use crate::{ANSWER_BYTES, Client, Cut, Failure, INTERACTIVE, LARGEST_OPERATION, Relayed};
use std::time::Instant;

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
        // Only the answer's arrival takes longer for a larger page: connecting
        // and the wait for it to begin don't.
        let took = started.elapsed();
        let larger = took + answer.arrived.took.saturating_mul(GROWTH as u32 - 1);
        if answer.arrived.bytes.saturating_mul(GROWTH) <= ANSWER_BYTES
            && larger <= client.timeouts.whole.saturating_sub(took)
        {
            self.size = asked.saturating_mul(GROWTH).min(PAGE);
        }
        Ok(Some(Fetched {
            last: answer.caught.ops.len() < asked,
            ops: answer.caught.ops,
        }))
    }
}

// A small page of the largest operations fits.
const _: () = assert!(SMALL_PAGE * LARGEST_OPERATION < ANSWER_BYTES);
