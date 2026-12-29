//! The shape every new human note must follow: Markdown with six level-2
//! headings, in a fixed order, each with text under it, so a person reads
//! what the entry is, what the agent needs from them, why, the options, the
//! agent's recommendation, and how to answer.
//!
//! Only new writes are checked: notes stored before the rule stay as they
//! are.

use crate::error::{Error, ErrorCode};
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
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

/// The template [`TEMPLATE_COMMAND`] prints and a refusal shows: each
/// required heading with a comment that says what goes under it. [`check`]
/// refuses a note until each section is filled in (`agent-paper-cuts`
/// FR-044) and none of these comments is left (#429).
pub const TEMPLATE: &str = "\
<!-- Write your text in place of each comment below, and delete this one. A note that still holds any of them is refused. -->

## What this is

<!-- Context first: what the entry is, and what a person new to the project must know to follow the rest. -->

## What I need from you

<!-- The exact decision, answer, or action you need from the person. -->

## Why it needs you

<!-- Why you can't do it yourself. -->

## Options

<!-- A numbered list: each option, and what happens if the person picks it. -->

## My recommendation

<!-- The option you recommend, and why. -->

## How to answer

<!-- The exact commands, links, or words the person uses to answer. -->
";

/// The command that prints [`TEMPLATE`]; it works anywhere.
pub const TEMPLATE_COMMAND: &str = "orcnotes entry human-note --template";

/// The rule as a phrase for refusals: "Markdown with these level-2
/// headings, in this order, each with text under it: `## What this is`, …",
/// and the command that prints them with their guidance.
pub fn rule() -> String {
    let headings: Vec<String> = HEADINGS
        .iter()
        .map(|heading| format!("`## {heading}`"))
        .collect();
    format!(
        "Markdown with these level-2 headings, in this order, each with text under it: {} (`{TEMPLATE_COMMAND}` prints them to fill in, each with what goes under it)",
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
    /// The comments of [`TEMPLATE`] the note still holds.
    pub template_comments: Vec<String>,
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
            clauses.push(format!(
                "it has no text under {} (raw HTML, comments, and images without alt text don't count)",
                list(&self.empty)
            ));
        }
        if !self.template_comments.is_empty() {
            clauses.push(format!(
                "it still holds comments of the template, which the desktop app shows as text; remove each: {}",
                list(&self.template_comments)
            ));
        }
        clauses.join("; ")
    }

    /// Whether a required heading is missing, empty, or wrong, beside any
    /// comment of the template left.
    pub fn with_headings(&self) -> bool {
        [
            &self.missing,
            &self.out_of_order,
            &self.repeated,
            &self.empty,
        ]
        .iter()
        .any(|headings| !headings.is_empty())
    }

    /// The problems as refusal details: each non-empty list under its name.
    pub fn details(&self) -> Map<String, Value> {
        let mut details = Map::new();
        for (key, headings) in [
            ("missing", &self.missing),
            ("out_of_order", &self.out_of_order),
            ("repeated", &self.repeated),
            ("empty", &self.empty),
            ("template_comments", &self.template_comments),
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
/// lacks `## Options`". With `headings`, a heading is missing, empty, or
/// wrong, and the message ends with the rule and [`TEMPLATE`]; without it,
/// only the template's comments are left, which `describe` names
/// (agent-paper-cuts FR-062).
pub fn refusal(describe: String, headings: bool, details: Value) -> Error {
    let way_on = if headings {
        format!(
            "Write the note as Markdown with these level-2 headings, in this order, each with text under it (other headings and Markdown may go between them), then run the command again:\n\n{TEMPLATE}"
        )
    } else {
        "Then run the command again".to_owned()
    };
    Error::new(ErrorCode::HumanNoteInvalid, format!("{describe}. {way_on}")).with_details(details)
}

/// Checks `text` against the shape, returning what is wrong, or `None` when
/// it follows it. The note is parsed as CommonMark, so it is judged as a
/// person sees it rendered: a required heading must be a top-level ATX
/// `##` heading, outside code blocks, quotes, and lists, and a section has
/// text only when something visible renders under it. A leading byte-order
/// mark is ignored. A replay takes a note with the template's comments, which
/// releases to 0.11.0 let through (#429).
pub fn check(text: &str) -> Option<ShapeProblems> {
    let sections = sections(text);
    let mut problems = ShapeProblems::default();
    // Each required heading's first appearance and its index in HEADINGS.
    let mut appearances: Vec<(usize, usize)> = Vec::new();
    for (index, heading) in HEADINGS.iter().enumerate() {
        let found: Vec<&Section> = sections
            .iter()
            .filter(|section| section.required_kind && section.heading == *heading)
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
    if !crate::sync::scope::replaying() {
        problems.template_comments = template_comments(text);
    }
    (problems != ShapeProblems::default()).then_some(problems)
}

/// The comments of [`TEMPLATE`] that `text` holds as raw HTML, in the
/// template's order. The desktop app shows raw HTML as text, so the person
/// would read the guidance meant for the agent. One quoted as code is there
/// to be read, and one with other words is the note's own. What the parser
/// gives as the HTML's text is compared, not the note's source, where each
/// line of a comment wrapped inside a quote starts with `>`.
fn template_comments(text: &str) -> Vec<String> {
    let mut html: Vec<String> = Vec::new();
    for event in Parser::new_ext(without_bom(text), Options::empty()) {
        match event {
            Event::Start(Tag::HtmlBlock) => html.push(String::new()),
            // The lines of the block that was just opened.
            Event::Html(line) => {
                if let Some(block) = html.last_mut() {
                    block.push_str(&line);
                }
            }
            // The parser leaves a quote's `>` in a comment inside a sentence.
            // No other line of one starts so: there it would open a quote.
            Event::InlineHtml(inline) => {
                let lines = inline
                    .lines()
                    .map(|line| line.trim_start_matches([' ', '>']));
                html.push(lines.collect::<Vec<_>>().join("\n"));
            }
            _ => {}
        }
    }
    let html: Vec<String> = html.iter().map(|html| one_line(html)).collect();
    TEMPLATE
        .lines()
        .filter(|line| line.starts_with("<!--"))
        .filter(|comment| html.iter().any(|html| html.contains(comment)))
        .map(str::to_owned)
        .collect()
}

/// `text` with each run of whitespace as one space, so a comment that was
/// wrapped reads as it was written.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A top-level heading of level 1 or 2, which ends the section before it,
/// and whether visible text renders under it before the next one.
struct Section {
    /// Whether it is an ATX `##` heading, the only kind that can be a
    /// required one; a Setext heading or a level-1 heading only ends the
    /// section before it.
    required_kind: bool,
    /// Its rendered text, trimmed of whitespace and invisible characters.
    heading: String,
    position: usize,
    has_text: bool,
}

/// The text without a leading byte-order mark, which an editor may save at
/// the start of a `--human-note-file`.
pub fn without_bom(text: &str) -> &str {
    text.strip_prefix('\u{FEFF}').unwrap_or(text)
}

/// The note's top-level level-1 and level-2 headings, as the CommonMark
/// parser reads them, each with whether visible text renders under it.
/// Text counts from text and code events, including code blocks and the
/// text of deeper headings and of headings inside quotes or lists, and an
/// image's alt text. Raw HTML (comments and `<img>` tags included), an image
/// without alt text, thematic breaks, and breaks never count: the desktop
/// app doesn't render raw HTML, so a person sees no text there.
fn sections(text: &str) -> Vec<Section> {
    let text = without_bom(text);
    let mut sections: Vec<Section> = Vec::new();
    // How many quotes, lists, and other containers enclose the current event.
    let mut depth = 0usize;
    // The heading being read, while inside a top-level level-1 or level-2
    // heading.
    let mut heading: Option<Section> = None;
    for (event, range) in Parser::new_ext(text, Options::empty()).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. })
                if depth == 0 && matches!(level, HeadingLevel::H1 | HeadingLevel::H2) =>
            {
                heading = Some(Section {
                    required_kind: level == HeadingLevel::H2 && is_atx(&text[range]),
                    heading: String::new(),
                    position: sections.len(),
                    has_text: false,
                });
            }
            Event::End(TagEnd::Heading(_)) if depth == 0 && heading.is_some() => {
                if let Some(mut done) = heading.take() {
                    done.heading = trim_invisible(&done.heading).to_owned();
                    sections.push(done);
                }
            }
            Event::Start(tag) if is_container(&tag) => depth += 1,
            Event::End(end) if is_container_end(&end) => depth = depth.saturating_sub(1),
            Event::Text(content) | Event::Code(content) => match heading.as_mut() {
                Some(open) => open.heading.push_str(&content),
                None if visible(&content) => mark_text(&mut sections),
                None => {}
            },
            _ => {}
        }
    }
    sections
}

/// The Markdown under the note's first top-level ATX `## <heading>`, up to
/// the next top-level level-1 or level-2 heading, without its HTML comments,
/// which a person doesn't see, and trimmed; `None` when the note has no such
/// heading or nothing but whitespace and comments under it. It reads the
/// note as [`check`] does, so a heading inside a code block, quote, or list
/// doesn't count, and deeper headings stay part of the text.
pub fn section(text: &str, heading: &str) -> Option<String> {
    let text = without_bom(text);
    let mut depth = 0usize;
    // The top-level heading being read: whether it's an ATX `##` one, and
    // its text so far.
    let mut open: Option<(bool, String)> = None;
    // Where the wanted section's text starts, once its heading is read.
    let mut start: Option<usize> = None;
    let mut end = text.len();
    // The raw HTML of the wanted section, where its comments are.
    let mut html: Vec<std::ops::Range<usize>> = Vec::new();
    for (event, range) in Parser::new_ext(text, Options::empty()).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. })
                if depth == 0 && matches!(level, HeadingLevel::H1 | HeadingLevel::H2) =>
            {
                if start.is_some() {
                    end = range.start;
                    break;
                }
                open = Some((
                    level == HeadingLevel::H2 && is_atx(&text[range]),
                    String::new(),
                ));
            }
            Event::End(TagEnd::Heading(_)) if depth == 0 && open.is_some() => {
                if let Some((atx, read)) = open.take()
                    && atx
                    && trim_invisible(&read) == heading
                {
                    start = Some(range.end);
                }
            }
            Event::Start(Tag::HtmlBlock) | Event::InlineHtml(_) if start.is_some() => {
                html.push(range);
            }
            Event::Start(tag) if is_container(&tag) => depth += 1,
            Event::End(end) if is_container_end(&end) => depth = depth.saturating_sub(1),
            Event::Text(content) | Event::Code(content) => {
                if let Some((_, read)) = open.as_mut() {
                    read.push_str(&content);
                }
            }
            _ => {}
        }
    }
    let mut found = String::new();
    let mut from = start?;
    for range in html {
        found.push_str(&text[from..range.start]);
        found.push_str(&without_comments(&text[range.clone()]));
        from = range.end;
    }
    found.push_str(&text[from..end]);
    let found = found.trim();
    visible(found).then(|| found.to_owned())
}

/// The raw HTML `html` without its comments. As CommonMark reads them,
/// `<!-->` and `<!--->` are whole comments, and one that isn't closed runs to
/// the end.
fn without_comments(html: &str) -> String {
    let mut kept = String::new();
    let mut rest = html;
    while let Some((before, comment)) = rest.split_once("<!--") {
        kept.push_str(before);
        rest = comment
            .strip_prefix('>')
            .or_else(|| comment.strip_prefix("->"))
            .or_else(|| comment.split_once("-->").map(|(_, after)| after))
            .unwrap_or_default();
    }
    kept + rest
}

fn mark_text(sections: &mut [Section]) {
    if let Some(last) = sections.last_mut() {
        last.has_text = true;
    }
}

/// Whether a block can hold headings that aren't top-level ones. The parser
/// runs with no extensions, so quotes and lists are the only ones.
fn is_container(tag: &Tag<'_>) -> bool {
    matches!(tag, Tag::BlockQuote(_) | Tag::List(_) | Tag::Item)
}

fn is_container_end(end: &TagEnd) -> bool {
    matches!(end, TagEnd::BlockQuote(_) | TagEnd::List(_) | TagEnd::Item)
}

/// Whether a heading's source is an ATX heading (`## Options`) rather than a
/// Setext one (`Options` over `---`): after up to three spaces, one to six
/// `#`s, then a space, a tab, or the end of the line. The parser's heading
/// event doesn't say which kind it read, so the source decides.
fn is_atx(source: &str) -> bool {
    let rest = source.trim_start_matches(' ');
    if source.len() - rest.len() > 3 {
        return false;
    }
    let hashes = rest.len() - rest.trim_start_matches('#').len();
    let after = &rest[hashes..];
    (1..=6).contains(&hashes) && (after.is_empty() || after.starts_with([' ', '\t', '\r', '\n']))
}

/// Whether `text` holds anything a reader sees: a character that is neither
/// whitespace nor [`invisible`].
fn visible(text: &str) -> bool {
    text.chars().any(|c| !c.is_whitespace() && !invisible(c))
}

/// `text` without whitespace or [`invisible`] characters at either end.
fn trim_invisible(text: &str) -> &str {
    text.trim_matches(|c: char| c.is_whitespace() || invisible(c))
}

/// Whether `c` renders as nothing: a Unicode format character (category
/// `Cf`, such as a zero-width space or a direction mark), or one of the
/// other default-ignorable characters, such as the combining grapheme joiner
/// and the variation selectors.
fn invisible(c: char) -> bool {
    FORMAT
        .iter()
        .chain(&OTHER_IGNORABLE)
        .any(|(first, last)| (*first..=*last).contains(&c))
}

/// Every character in Unicode category `Cf` (format), as of Unicode 17.0.
const FORMAT: [(char, char); 21] = [
    ('\u{00AD}', '\u{00AD}'),
    ('\u{0600}', '\u{0605}'),
    ('\u{061C}', '\u{061C}'),
    ('\u{06DD}', '\u{06DD}'),
    ('\u{070F}', '\u{070F}'),
    ('\u{0890}', '\u{0891}'),
    ('\u{08E2}', '\u{08E2}'),
    ('\u{180E}', '\u{180E}'),
    ('\u{200B}', '\u{200F}'),
    ('\u{202A}', '\u{202E}'),
    ('\u{2060}', '\u{2064}'),
    ('\u{2066}', '\u{206F}'),
    ('\u{FEFF}', '\u{FEFF}'),
    ('\u{FFF9}', '\u{FFFB}'),
    ('\u{110BD}', '\u{110BD}'),
    ('\u{110CD}', '\u{110CD}'),
    ('\u{13430}', '\u{1343F}'),
    ('\u{1BCA0}', '\u{1BCA3}'),
    ('\u{1D173}', '\u{1D17A}'),
    ('\u{E0001}', '\u{E0001}'),
    ('\u{E0020}', '\u{E007F}'),
];

/// The assigned default-ignorable characters outside `Cf`: the combining
/// grapheme joiner, the Hangul fillers, two Khmer vowels that render as
/// nothing, and the variation selectors.
const OTHER_IGNORABLE: [(char, char); 9] = [
    ('\u{034F}', '\u{034F}'),
    ('\u{115F}', '\u{1160}'),
    ('\u{17B4}', '\u{17B5}'),
    ('\u{180B}', '\u{180D}'),
    ('\u{180F}', '\u{180F}'),
    ('\u{3164}', '\u{3164}'),
    ('\u{FE00}', '\u{FE0F}'),
    ('\u{FFA0}', '\u{FFA0}'),
    ('\u{E0100}', '\u{E01EF}'),
];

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
