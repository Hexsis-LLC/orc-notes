//! The proof `orcnotes session check --have-all` asks for: the last five
//! words of two of the instructions listed, which the list doesn't print
//! (agent-paper-cuts FR-051 to FR-056, ADR 0022). An agent whose context was
//! compacted can't give them, so it can't say that it has every instruction.
//!
//! Both functions are pure. The pick is worked out again on each print and
//! each answer, and nothing about it or an answer is stored.

use crate::context_check::CUE_WORDS;

/// How many of an instruction's last words prove it.
pub const PROVE_WORDS: usize = 5;

/// How many instructions a context check asks about.
const ASKED: usize = 2;

/// An instruction that applies to the session.
#[derive(Debug, Clone, Copy)]
pub struct Candidate<'a> {
    pub id: &'a str,
    pub gid: &'a str,
    pub text: &'a str,
}

/// The IDs of the instructions to prove in the context check of the session
/// `session`, a global ID, that counts from its event `event`: two of
/// `listed`, or fewer when fewer can be asked about (FR-052).
///
/// They come in the order of a hash of the session, the event, and the
/// instruction, so every print of one check names the same ones, the next
/// check names others, and the agent can't choose (FR-053). One the list
/// prints whole is never asked about. Those with none of their last words in
/// the list come first, then those with some, and last those with all of
/// them, which prove nothing. Of several with the same text, one is asked
/// about.
pub fn pick<'a>(session: &str, event: i64, listed: &[Candidate<'a>]) -> Vec<&'a str> {
    let mut asked: Vec<(Shown, u64, Candidate)> = listed
        .iter()
        .filter(|it| !printed_whole(it.text))
        .map(|it| {
            let order = hash(&[session, &event.to_string(), it.gid]);
            (shown(it.text), order, *it)
        })
        .collect();
    asked.sort_by_key(|(shown, order, it)| (*shown, *order, it.gid));
    let mut picked: Vec<Candidate> = Vec::new();
    for (_, _, it) in asked {
        if picked.len() < ASKED && !picked.iter().any(|other| other.text == it.text) {
            picked.push(it);
        }
    }
    picked.into_iter().map(|it| it.id).collect()
}

/// Whether `given` proves the instruction `text`: its letters and digits,
/// whatever their case, are the end of the instruction's, and at least as
/// long as those of its last five words (FR-054). Spaces, punctuation, and
/// every other character are ignored, so a quote or a backtick that a shell
/// dropped doesn't matter. A letter in another Unicode encoding (`é` as one
/// character or as two), or one whose cases don't pair one to one (`ß`, a
/// final `ς`), counts as different, so words copied as printed always pass.
pub fn proves(text: &str, given: &str) -> bool {
    let asked: String = last_words(text).map(|(_, word)| letters(word)).collect();
    let given = letters(given);
    given.len() >= asked.len() && letters(text).ends_with(&given)
}

/// Whether the list prints the whole of `text` as its cue.
fn printed_whole(text: &str) -> bool {
    text.split_whitespace().count() <= CUE_WORDS
}

/// How many of the words that prove an instruction the list prints, the best
/// to ask about first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Shown {
    Nothing,
    Some,
    All,
}

/// How many of the words that prove `text` the list prints. One with no
/// letter or digit has no such word, so nothing is left to prove.
fn shown(text: &str) -> Shown {
    let hidden = |(at, _): (usize, &str)| at >= CUE_WORDS;
    if !last_words(text).any(hidden) {
        Shown::All
    } else if last_words(text).all(hidden) {
        Shown::Nothing
    } else {
        Shown::Some
    }
}

/// The last [`PROVE_WORDS`] words of `text` that hold a letter or a digit,
/// or all of them when it has fewer, each with its place in `text`.
fn last_words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let words: Vec<(usize, &str)> = text
        .split_whitespace()
        .enumerate()
        .filter(|(_, word)| !letters(word).is_empty())
        .collect();
    let skipped = words.len().saturating_sub(PROVE_WORDS);
    words.into_iter().skip(skipped)
}

/// The letters and digits of `text`, in lower case.
fn letters(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter(|letter| letter.is_alphanumeric())
        .collect()
}

/// A hash of `parts` that no release may change: FNV-1a over them, each
/// ended by a zero byte, its bits then mixed so that parts that differ only
/// at the end don't sort together.
fn hash(parts: &[&str]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in part.bytes().chain([0]) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash = (hash ^ (hash >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    hash = (hash ^ (hash >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    hash ^ (hash >> 31)
}
