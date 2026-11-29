//! The shape every new human note must follow: Markdown with six level-2
//! headings, in a fixed order, each with text under it, so a person reads
//! what the entry is, what the agent needs from them, why, the options, the
//! agent's recommendation, and how to answer.
//!
//! Only new writes are checked: notes stored before the rule stay as they
//! are.

use crate::error::{Error, ErrorCode};
use serde_json::{Map, Value, json};

/// The level-2 headings a human note must have, in this order.
pub const HEADINGS: [&str; 6] = [
    "What this is",
    "What I need from you",
    "Why it needs you",
    "Options",
    "My recommendation",
    "How to answer",
];

/// The template a refusal shows: each required heading with a line that
/// says what goes under it. It follows the shape itself.
pub const TEMPLATE: &str = "\
## What this is

Context first: what the entry is, and what a person new to the project must know to follow the rest.

## What I need from you

The exact decision, answer, or action you need from the person.

## Why it needs you

Why you can't do it yourself.

## Options

1. The first option, and what happens if the person picks it.
2. The second option, and what happens if the person picks it.

## My recommendation

The option you recommend, and why.

## How to answer

The exact commands, links, or words the person uses to answer.
";

/// The rule as a phrase for refusals: "Markdown with these level-2
/// headings, in this order, each with text under it: `## What this is`, …".
pub fn rule() -> String {
    let headings: Vec<String> = HEADINGS
        .iter()
        .map(|heading| format!("`## {heading}`"))
        .collect();
    format!(
        "Markdown with these level-2 headings, in this order, each with text under it: {}",
        headings.join(", ")
    )
}

/// What is wrong with a note's shape. Each list holds heading lines such as
/// `## Options`, in the order of [`HEADINGS`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShapeProblems {
    /// Required headings the note doesn't have.
    pub missing: Vec<String>,
    /// Required headings that come before one they must follow.
    pub out_of_order: Vec<String>,
    /// Required headings the note has more than once.
    pub repeated: Vec<String>,
    /// Required headings with no text under them.
    pub empty: Vec<String>,
}

impl ShapeProblems {
    /// The problems as one clause, such as "it lacks `## Options`; it has no
    /// text under `## How to answer`".
    pub fn describe(&self) -> String {
        let mut clauses = Vec::new();
        let list = |headings: &[String]| {
            headings
                .iter()
                .map(|heading| format!("`{heading}`"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        if !self.missing.is_empty() {
            clauses.push(format!("it lacks {}", list(&self.missing)));
        }
        if !self.out_of_order.is_empty() {
            clauses.push(format!("it puts {} out of order", list(&self.out_of_order)));
        }
        if !self.repeated.is_empty() {
            clauses.push(format!("it repeats {}", list(&self.repeated)));
        }
        if !self.empty.is_empty() {
            clauses.push(format!("it has no text under {}", list(&self.empty)));
        }
        clauses.join("; ")
    }

    /// The problems as refusal details: each non-empty list under its name.
    pub fn details(&self) -> Map<String, Value> {
        let mut details = Map::new();
        for (key, headings) in [
            ("missing", &self.missing),
            ("out_of_order", &self.out_of_order),
            ("repeated", &self.repeated),
            ("empty", &self.empty),
        ] {
            if !headings.is_empty() {
                details.insert(key.to_owned(), json!(headings));
            }
        }
        details
    }
}

/// The `HUMAN_NOTE_INVALID` refusal for a note whose problems `describe`
/// says, such as "the human note doesn't follow the required shape: it
/// lacks `## Options`". The message ends with the rule and [`TEMPLATE`].
pub fn refusal(describe: String, details: Value) -> Error {
    Error::new(
        ErrorCode::HumanNoteInvalid,
        format!(
            "{describe}. Write the note as Markdown with these level-2 headings, in this order, each with text under it (other headings and Markdown may go between them), then run the command again:\n\n{TEMPLATE}"
        ),
    )
    .with_details(details)
}

/// Checks `text` against the shape, returning what is wrong, or `None` when
/// it follows it. It reads the note as CommonMark does where that matters: a
/// `##` line inside a fenced code block or an HTML comment isn't a heading,
/// and a line that renders as nothing, such as a comment, a thematic break,
/// a fence line, or only whitespace, isn't text under a heading. A leading
/// byte-order mark is ignored.
pub fn check(text: &str) -> Option<ShapeProblems> {
    let sections = sections(text);
    let mut problems = ShapeProblems::default();
    // Each required heading's first appearance and its index in HEADINGS.
    let mut appearances: Vec<(usize, usize)> = Vec::new();
    for (index, heading) in HEADINGS.iter().enumerate() {
        let found: Vec<&Section> = sections
            .iter()
            .filter(|section| section.level == 2 && section.heading == *heading)
            .collect();
        let line = format!("## {heading}");
        match found.as_slice() {
            [] => problems.missing.push(line),
            [first, rest @ ..] => {
                if !rest.is_empty() {
                    problems.repeated.push(line.clone());
                }
                if found.iter().any(|section| !section.has_text) {
                    problems.empty.push(line);
                }
                appearances.push((first.position, index));
            }
        }
    }
    appearances.sort_unstable();
    // The indexes in HEADINGS, in the order the note has them.
    let order: Vec<usize> = appearances.iter().map(|(_, index)| *index).collect();
    let in_order = longest_increasing(&order);
    for (index, heading) in HEADINGS.iter().enumerate() {
        if order.contains(&index) && !in_order.contains(&index) {
            problems.out_of_order.push(format!("## {heading}"));
        }
    }
    (problems != ShapeProblems::default()).then_some(problems)
}

/// A heading of level 1 or 2 and whether any text follows it before the
/// next such heading.
struct Section {
    level: usize,
    heading: String,
    position: usize,
    has_text: bool,
}

/// An open fenced code block: its fence character and length, and how far
/// list markers indented its opening line, which its closing line may match.
struct Fence {
    mark: char,
    length: usize,
    list_width: usize,
}

/// The text without a leading byte-order mark, which an editor may save at
/// the start of a `--human-note-file`.
pub fn without_bom(text: &str) -> &str {
    text.strip_prefix('\u{FEFF}').unwrap_or(text)
}

/// The note's level-1 and level-2 headings, outside fenced code blocks and
/// HTML comments, each with whether visible text follows it. Deeper headings
/// and the visible lines inside a fenced block count as text.
fn sections(text: &str) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    let mut fence: Option<Fence> = None;
    let mut in_comment = false;
    for line in without_bom(text).lines() {
        if let Some(open) = &fence {
            if closes(line, open) {
                fence = None;
            } else if visible(line) {
                mark_text(&mut sections);
            }
            continue;
        }
        let line = if in_comment {
            match line.find("-->") {
                // The comment ends here; what follows it is read below.
                Some(end) => &line[end + 3..],
                None => continue,
            }
        } else {
            if let Some(open) = opening_fence(line) {
                fence = Some(open);
                continue;
            }
            if let Some((level, heading)) = atx_heading(line)
                && level <= 2
            {
                sections.push(Section {
                    level,
                    heading: heading.to_owned(),
                    position: sections.len(),
                    has_text: false,
                });
                continue;
            }
            line
        };
        let (shown, unclosed) = without_comments(line);
        in_comment = unclosed;
        if visible(&shown) && !thematic_break(&shown) {
            mark_text(&mut sections);
        }
    }
    sections
}

fn mark_text(sections: &mut [Section]) {
    if let Some(last) = sections.last_mut() {
        last.has_text = true;
    }
}

/// The line with each HTML comment taken out, and whether a comment it
/// opens runs past its end.
fn without_comments(line: &str) -> (String, bool) {
    let mut shown = String::new();
    let mut rest = line;
    while let Some(start) = rest.find("<!--") {
        shown.push_str(&rest[..start]);
        match rest[start + 4..].find("-->") {
            Some(end) => rest = &rest[start + 4 + end + 3..],
            None => return (shown, true),
        }
    }
    shown.push_str(rest);
    (shown, false)
}

/// Whether `text` holds anything a reader sees: a character that is neither
/// whitespace nor one of the zero-width characters.
fn visible(text: &str) -> bool {
    const INVISIBLE: [char; 7] = [
        '\u{200B}', '\u{200C}', '\u{200D}', '\u{2060}', '\u{FEFF}', '\u{00AD}', '\u{180E}',
    ];
    text.chars()
        .any(|c| !c.is_whitespace() && !INVISIBLE.contains(&c))
}

/// Whether the line is a thematic break: up to three spaces of indent, then
/// three or more of one of `-`, `*`, or `_`, with only spaces or tabs
/// between them.
fn thematic_break(line: &str) -> bool {
    let Some(rest) = indented(line) else {
        return false;
    };
    let marks: Vec<char> = rest.chars().filter(|c| *c != ' ' && *c != '\t').collect();
    marks.len() >= 3 && ['-', '*', '_'].contains(&marks[0]) && marks.iter().all(|c| *c == marks[0])
}

/// An ATX heading's level and text, without its closing `#`s, as CommonMark
/// reads it: up to three spaces of indent, one to six `#`s, then a space or
/// the end of the line.
fn atx_heading(line: &str) -> Option<(usize, &str)> {
    let rest = indented(line)?;
    let level = rest.len() - rest.trim_start_matches('#').len();
    if !(1..=6).contains(&level) {
        return None;
    }
    let after = &rest[level..];
    if !after.is_empty() && !after.starts_with([' ', '\t']) {
        return None;
    }
    let text = after.trim();
    let unclosed = text.trim_end_matches('#');
    let text = if unclosed.is_empty() {
        unclosed
    } else if unclosed.ends_with([' ', '\t']) {
        unclosed.trim_end()
    } else {
        text
    };
    Some((level, text))
}

/// The fence a line opens: after any blockquote and list markers, up to
/// three spaces of indent, then three or more backticks or tildes. A
/// backtick run followed by another backtick on the line is a code span,
/// not a fence.
fn opening_fence(line: &str) -> Option<Fence> {
    let (rest, list_width) = without_containers(line);
    let (mark, length, info) = fence_run(indented(rest)?)?;
    if mark == '`' && info.contains('`') {
        return None;
    }
    Some(Fence {
        mark,
        length,
        list_width,
    })
}

/// Whether the line closes `open`: after any blockquote markers, indented no
/// further than the list markers before the opening fence plus three
/// spaces, a run of the same character at least as long, then only
/// whitespace.
fn closes(line: &str, open: &Fence) -> bool {
    let mut rest = line;
    while let Some(after) = blockquote_marker(rest) {
        rest = after;
    }
    let indent = rest.len() - rest.trim_start_matches(' ').len();
    if indent > open.list_width + 3 {
        return false;
    }
    matches!(
        fence_run(&rest[indent..]),
        Some((mark, length, after)) if mark == open.mark && length >= open.length && after.trim().is_empty()
    )
}

/// A fence's character, length, and the rest of its line, when `text`
/// starts with three or more backticks or tildes.
fn fence_run(text: &str) -> Option<(char, usize, &str)> {
    let mark = text.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let length = text.len() - text.trim_start_matches(mark).len();
    (length >= 3).then(|| (mark, length, &text[length..]))
}

/// The line after its blockquote and list markers, and how many bytes the
/// list markers and their indent took. A line with no markers comes back
/// whole, so the usual indent rules apply to it.
fn without_containers(line: &str) -> (&str, usize) {
    let mut rest = line;
    let mut list_width = 0;
    loop {
        if let Some(after) = blockquote_marker(rest) {
            rest = after;
        } else if let Some(after) = list_marker(rest) {
            list_width += rest.len() - after.len();
            rest = after;
        } else {
            return (rest, list_width);
        }
    }
}

/// The text after a blockquote marker: spaces, `>`, and one optional space.
fn blockquote_marker(text: &str) -> Option<&str> {
    let after = text.trim_start_matches(' ').strip_prefix('>')?;
    Some(after.strip_prefix(' ').unwrap_or(after))
}

/// The text after a list marker: spaces, then `-`, `*`, or `+`, or one to
/// nine digits and `.` or `)`, then one space.
fn list_marker(text: &str) -> Option<&str> {
    let trimmed = text.trim_start_matches(' ');
    let after = if let Some(after) = trimmed.strip_prefix(['-', '*', '+']) {
        after
    } else {
        let digits = trimmed.len()
            - trimmed
                .trim_start_matches(|c: char| c.is_ascii_digit())
                .len();
        if !(1..=9).contains(&digits) {
            return None;
        }
        trimmed[digits..].strip_prefix(['.', ')'])?
    };
    after.strip_prefix(' ')
}

/// The line without up to three spaces of indent, or `None` when it is
/// indented more, which makes it code rather than a heading or fence.
fn indented(line: &str) -> Option<&str> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    (indent <= 3).then(|| &line[indent..])
}

/// The longest increasing run of `values`, not necessarily contiguous, as
/// the values it keeps: the headings already in order. The rest are out of
/// order.
fn longest_increasing(values: &[usize]) -> Vec<usize> {
    let mut best: Vec<Vec<usize>> = Vec::with_capacity(values.len());
    for (i, value) in values.iter().enumerate() {
        let mut run = vec![*value];
        for j in 0..i {
            if values[j] < *value && best[j].len() + 1 > run.len() {
                run = best[j].clone();
                run.push(*value);
            }
        }
        best.push(run);
    }
    best.into_iter().max_by_key(Vec::len).unwrap_or_default()
}
