//! The proof `session check --have-all` asks for (agent-paper-cuts FR-052 to
//! FR-054, AC-051): which two instructions it names, for every set of up to
//! four, and which answers count. What is expected here is worked out from
//! the spec's text over a list of words, not by the code under test.

use orcnotes_core::context_proof::{Candidate, pick, proves};
use std::collections::BTreeSet;
use std::sync::OnceLock;

/// The first words of an instruction that the list prints, and the last
/// words the proof asks for.
const FIVE: usize = 5;

/// How a separator such as `/` sits between an instruction's words. It
/// stands alone, so the list counts it as a word and the proof doesn't.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Separators {
    None,
    BetweenAll,
    AtTheEnd,
}

const SEPARATORS: [Separators; 3] = [
    Separators::None,
    Separators::BetweenAll,
    Separators::AtTheEnd,
];

/// An instruction of `words` words, none of which any other shape has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Shape {
    words: usize,
    separators: Separators,
}

/// Every shape: 0 to 12 words with each kind of separator.
fn shapes() -> Vec<Shape> {
    (0..=12)
        .flat_map(|words| SEPARATORS.map(|separators| Shape { words, separators }))
        .collect()
}

/// What stands between two spaces: a word, or a separator.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Word(String),
    Separator,
}

impl Shape {
    fn tokens(self) -> Vec<Token> {
        let kind = match self.separators {
            Separators::None => "n",
            Separators::BetweenAll => "b",
            Separators::AtTheEnd => "e",
        };
        let mut tokens = Vec::new();
        for word in 0..self.words {
            if self.separators == Separators::BetweenAll && word > 0 {
                tokens.push(Token::Separator);
            }
            tokens.push(Token::Word(format!("{kind}{}w{word}", self.words)));
        }
        if self.separators == Separators::AtTheEnd {
            tokens.extend([Token::Separator, Token::Separator]);
        }
        tokens
    }

    fn text(self) -> String {
        join(&self.tokens())
    }

    /// The list prints it whole, so it proves nothing.
    fn printed_whole(self) -> bool {
        self.tokens().len() <= FIVE
    }

    /// Where its last five words stand, or all of them when it has fewer.
    fn asked(self) -> Vec<usize> {
        let words: Vec<usize> = self
            .tokens()
            .iter()
            .enumerate()
            .filter(|(_, token)| matches!(token, Token::Word(_)))
            .map(|(at, _)| at)
            .collect();
        words[words.len().saturating_sub(FIVE)..].to_vec()
    }

    /// None of the words it's asked for is printed.
    fn hides_them_all(self) -> bool {
        !self.asked().is_empty() && self.asked().iter().all(|at| *at >= FIVE)
    }

    /// Some of the words it's asked for aren't printed.
    fn hides_any(self) -> bool {
        self.asked().iter().any(|at| *at >= FIVE)
    }
}

fn join(tokens: &[Token]) -> String {
    tokens
        .iter()
        .map(|token| match token {
            Token::Word(word) => word.as_str(),
            Token::Separator => "/",
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Every set of up to four of `shapes`, a shape taken twice included, which
/// is an instruction and its copy.
fn sets(shapes: &[Shape]) -> Vec<Vec<Shape>> {
    let mut all: Vec<Vec<Shape>> = vec![Vec::new()];
    let mut last: Vec<(usize, Vec<Shape>)> = vec![(0, Vec::new())];
    for _ in 0..4 {
        last = last
            .iter()
            .flat_map(|(from, set)| {
                (*from..shapes.len()).map(move |at| {
                    let mut set = set.clone();
                    set.push(shapes[at]);
                    (at, set)
                })
            })
            .collect();
        all.extend(last.iter().map(|(_, set)| set.clone()));
    }
    all
}

/// Every set of up to four instructions, with the shapes picked from it in
/// one context check. Worked out once for the tests that share it.
fn cases() -> &'static [(Vec<Shape>, Vec<Shape>)] {
    static CASES: OnceLock<Vec<(Vec<Shape>, Vec<Shape>)>> = OnceLock::new();
    CASES.get_or_init(|| {
        let shapes = shapes();
        let texts: Vec<(Shape, String)> = shapes.iter().map(|it| (*it, it.text())).collect();
        let text = |shape: &Shape| &texts.iter().find(|(it, _)| it == shape).unwrap().1;
        let ids = ["i1", "i2", "i3", "i4"];
        sets(&shapes)
            .into_iter()
            .map(|set| {
                let listed: Vec<Candidate> = set
                    .iter()
                    .zip(ids)
                    .map(|(shape, id)| Candidate {
                        id,
                        gid: id,
                        text: text(shape),
                    })
                    .collect();
                let picked = pick("session", 7, &listed)
                    .iter()
                    .map(|id| set[ids.iter().position(|other| other == id).unwrap()])
                    .collect();
                (set, picked)
            })
            .collect()
    })
}

/// Runs `check` on every set of up to four instructions and what is picked
/// from it, and fails with the first set it finds wrong.
fn for_every_set(check: impl Fn(&[Shape], &[Shape]) -> bool) {
    assert!(cases().len() > 100_000, "{}", cases().len());
    for (set, picked) in cases() {
        assert!(check(set, picked), "from {set:?} it picked {picked:?}");
    }
}

/// Every shape picked from any of the sets.
fn ever_picked() -> BTreeSet<Shape> {
    let picked: BTreeSet<Shape> = cases().iter().flat_map(|(_, it)| it.clone()).collect();
    assert!(!picked.is_empty());
    picked
}

fn distinct(set: &[Shape], keep: impl Fn(Shape) -> bool) -> usize {
    set.iter()
        .copied()
        .filter(|shape| keep(*shape))
        .collect::<BTreeSet<_>>()
        .len()
}

mod given_every_set_of_up_to_four_instructions {
    use super::*;

    #[test]
    fn then_it_picks_two_or_as_many_different_ones_as_arent_printed_whole() {
        for_every_set(|set, picked| {
            picked.len() == distinct(set, |shape| !shape.printed_whole()).min(2)
        });
    }

    #[test]
    fn then_it_never_picks_one_that_is_printed_whole() {
        for_every_set(|_, picked| !picked.iter().any(|shape| shape.printed_whole()));
    }

    #[test]
    fn then_it_never_picks_two_with_the_same_text() {
        for_every_set(|_, picked| distinct(picked, |_| true) == picked.len());
    }

    #[test]
    fn then_those_that_print_none_of_the_words_asked_come_first() {
        for_every_set(|set, picked| {
            distinct(picked, Shape::hides_them_all) == distinct(set, Shape::hides_them_all).min(2)
        });
    }

    #[test]
    fn then_one_that_hides_no_word_asked_for_comes_last() {
        for_every_set(|set, picked| {
            distinct(picked, Shape::hides_any) == distinct(set, Shape::hides_any).min(2)
        });
    }

    #[test]
    fn then_the_printed_words_prove_none_that_hides_a_word_asked_for() {
        for shape in ever_picked().into_iter().filter(|it| it.hides_any()) {
            let printed = &shape.tokens()[..FIVE];
            let proved = (0..=FIVE).any(|from| proves(&shape.text(), &join(&printed[from..])));
            assert!(!proved, "{shape:?}");
        }
    }

    #[test]
    fn then_the_whole_text_proves_each_picked() {
        for shape in ever_picked() {
            assert!(proves(&shape.text(), &shape.text()), "{shape:?}");
        }
    }

    #[test]
    fn then_the_last_five_words_prove_each_picked() {
        for shape in ever_picked() {
            let tokens = shape.tokens();
            let asked: Vec<Token> = shape.asked().iter().map(|at| tokens[*at].clone()).collect();
            assert!(proves(&shape.text(), &join(&asked)), "{shape:?}");
        }
    }
}

mod given_six_long_instructions {
    use super::*;

    const TEXTS: [&str; 6] = [
        "One a b c d e f g h i j",
        "Two a b c d e f g h i j",
        "Three a b c d e f g h i j",
        "Four a b c d e f g h i j",
        "Five a b c d e f g h i j",
        "Six a b c d e f g h i j",
    ];

    fn listed() -> Vec<Candidate<'static>> {
        ["i1", "i2", "i3", "i4", "i5", "i6"]
            .into_iter()
            .zip(TEXTS)
            .map(|(id, text)| Candidate { id, gid: id, text })
            .collect()
    }

    #[test]
    fn when_they_are_listed_in_another_order_then_the_pick_is_the_same() {
        let mut turned = listed();
        turned.reverse();
        assert_eq!(pick("s", 1, &listed()), pick("s", 1, &turned));
    }

    #[test]
    fn when_the_context_check_changes_then_every_one_is_picked_in_time() {
        let picked: BTreeSet<&str> = (1..=60)
            .flat_map(|event| pick("s", event, &listed()))
            .collect();
        assert_eq!(picked.len(), TEXTS.len());
    }

    #[test]
    fn when_the_session_differs_then_the_pick_does_in_time() {
        let picks: BTreeSet<Vec<&str>> = (1..=20)
            .map(|session| pick(&format!("s{session}"), 1, &listed()))
            .collect();
        assert!(picks.len() > 1, "{picks:?}");
    }

    // The pick is in no file, so another release must work it out alike for
    // a check it prints and this one answers.
    #[test]
    fn then_the_pick_is_this_one() {
        assert_eq!(pick("s", 1, &listed()), ["i5", "i3"]);
    }
}

mod given_an_instruction_with_no_letter_or_digit {
    use super::*;

    const RULE: &str = "- - - - - - -";

    fn listed(others: &[&'static str]) -> Vec<Candidate<'static>> {
        let mut listed = vec![Candidate {
            id: "i1",
            gid: "i1",
            text: RULE,
        }];
        listed.extend(others.iter().map(|text| Candidate {
            id: text,
            gid: text,
            text,
        }));
        listed
    }

    // It proves nothing, so one that does goes before it.
    #[test]
    fn when_two_others_hide_words_then_it_isnt_picked() {
        let others = ["a b c d e f", "g h i j k l"];
        let never = (1..=20).all(|event| !pick("s", event, &listed(&others)).contains(&"i1"));
        assert!(never);
    }

    #[test]
    fn when_nothing_else_applies_then_it_is_picked() {
        assert_eq!(pick("s", 1, &listed(&[])), ["i1"]);
    }
}

/// An instruction's text, and its last five words.
const TEXT: &str = "Before you push, run `task fmt` and read each file's diff.";
const LAST: [&str; 5] = ["and", "read", "each", "file's", "diff."];

mod given_an_instructions_last_five_words {
    use super::*;

    #[test]
    fn when_given_as_they_are_then_they_prove_it() {
        assert!(proves(TEXT, &LAST.join(" ")));
    }

    #[test]
    fn when_more_than_five_are_given_then_they_prove_it() {
        for start in ["fmt` ", "`task fmt` ", "run `task fmt` "] {
            let given = format!("{start}{}", LAST.join(" "));
            assert!(proves(TEXT, &given), "{given}");
        }
    }

    #[test]
    fn when_one_is_dropped_then_they_prove_nothing() {
        for at in 0..LAST.len() {
            let mut words = LAST.to_vec();
            words.remove(at);
            assert!(!proves(TEXT, &words.join(" ")), "{words:?}");
        }
    }

    #[test]
    fn when_another_word_is_added_then_they_prove_nothing() {
        for at in 0..=LAST.len() {
            let mut words = LAST.to_vec();
            words.insert(at, "more");
            assert!(!proves(TEXT, &words.join(" ")), "{words:?}");
        }
    }

    #[test]
    fn when_one_is_changed_then_they_prove_nothing() {
        for at in 0..LAST.len() {
            let mut words = LAST.to_vec();
            words[at] = "other";
            assert!(!proves(TEXT, &words.join(" ")), "{words:?}");
        }
    }

    #[test]
    fn when_two_change_places_then_they_prove_nothing() {
        for at in 1..LAST.len() {
            let mut words = LAST.to_vec();
            words.swap(at - 1, at);
            assert!(!proves(TEXT, &words.join(" ")), "{words:?}");
        }
    }

    #[test]
    fn when_any_letters_case_changes_then_they_prove_it() {
        let given = LAST.join(" ");
        for at in 0..given.len() {
            let mut letters: Vec<char> = given.chars().collect();
            letters[at] = letters[at].to_ascii_uppercase();
            let given: String = letters.into_iter().collect();
            assert!(proves(TEXT, &given), "{given}");
        }
    }

    #[test]
    fn when_any_space_or_punctuation_is_dropped_then_they_prove_it() {
        let given = LAST.join(" ");
        for at in 0..given.len() {
            if given.as_bytes()[at].is_ascii_alphanumeric() {
                continue;
            }
            let mut given = given.clone();
            given.remove(at);
            assert!(proves(TEXT, &given), "{given}");
        }
    }

    #[test]
    fn when_a_space_or_punctuation_is_added_anywhere_then_they_prove_it() {
        let given = LAST.join(" ");
        for added in [' ', '\n', '`', '"', '.', '…', '/', '-'] {
            for at in 0..=given.len() {
                let mut given = given.clone();
                given.insert(at, added);
                assert!(proves(TEXT, &given), "{given}");
            }
        }
    }

    #[test]
    fn when_nothing_is_given_then_it_proves_nothing() {
        for given in ["", " ", "…", "<words>"] {
            assert!(!proves(TEXT, given), "{given}");
        }
    }
}

mod given_an_instruction_in_another_script {
    use super::*;

    const RULE: &str = "Schreibe jede Zusage auf, bevor du ÜBER MAẞE handelst.";

    #[test]
    fn when_its_last_words_are_given_in_another_case_then_they_prove_it() {
        assert!(proves(RULE, "bevor du über maße handelst"));
    }

    #[test]
    fn when_a_letter_loses_its_mark_then_they_prove_nothing() {
        assert!(!proves(RULE, "bevor du uber maße handelst"));
    }
}
