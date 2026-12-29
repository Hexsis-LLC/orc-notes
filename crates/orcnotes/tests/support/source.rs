//! The strings in the source of the crates that advise `orcnotes` commands,
//! for tests of what Orc Notes prints that no run could reach in full.

use std::path::{Path, PathBuf};

/// A string literal of the source.
#[derive(Debug, Clone)]
pub struct Literal {
    pub file: PathBuf,
    pub line: usize,
    /// Its text as written, with each line continuation joined.
    pub text: String,
    /// The `renamed` helper that reads it as a template, when one does.
    pub helper: Option<String>,
    /// What follows it in the source, up to the end of the helper's call.
    pub after: String,
}

impl Literal {
    /// The source of each value in the `&[…]` after a template.
    pub fn values(&self) -> Vec<String> {
        let list = self.after.trim_start().trim_start_matches(',').trim_start();
        let list = list
            .strip_prefix("&[")
            .unwrap_or_else(|| panic!("no values: {self}"));
        let (mut depth, mut values, mut value) = (0, Vec::new(), String::new());
        for c in list.chars() {
            match c {
                ']' if depth == 0 => break,
                ',' if depth == 0 => {
                    values.push(std::mem::take(&mut value));
                    continue;
                }
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth -= 1,
                _ => {}
            }
            value.push(c);
        }
        values.push(value);
        values
            .iter()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .collect()
    }
}

impl std::fmt::Display for Literal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}: {}", self.file.display(), self.line, self.text)
    }
}

/// Every source file of the core, the CLI, the sync client, and the desktop
/// app, with what it holds up to its test module. The sync server and the
/// release tools are left out.
pub fn sources() -> Vec<(PathBuf, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for folder in [
        "crates/orcnotes-core/src",
        "crates/orcnotes/src",
        "crates/orcnotes-sync-client/src",
        "apps/desktop/src-tauri/src",
    ] {
        let before = files.len();
        collect(&root.join(folder), &mut files);
        assert!(files.len() > before, "no source in {folder}");
    }
    files
}

fn collect(folder: &Path, files: &mut Vec<(PathBuf, String)>) {
    for entry in std::fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            let source = std::fs::read_to_string(&path)
                .unwrap()
                .replace("\r\n", "\n");
            let end = test_module(&source).unwrap_or(source.len());
            files.push((path, source[..end].to_owned()));
        }
    }
}

/// Where the test module at the end of `source` starts.
fn test_module(source: &str) -> Option<usize> {
    source
        .match_indices("\n#[cfg(")
        .map(|(at, _)| at + 1)
        .find(|at| {
            let mut lines = source[*at..].lines();
            let test = lines
                .next()
                .is_some_and(|line| line.contains("(test") || line.contains("all(test"));
            test && lines
                .find(|line| !line.starts_with("#["))
                .is_some_and(|line| line.starts_with("mod ") && line.ends_with('{'))
        })
}

/// The string literals of `source`, skipping comments.
pub fn literals(file: &Path, source: &str) -> Vec<Literal> {
    let bytes = source.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let rest = &source[at..];
        if rest.starts_with("//") {
            at += rest.find('\n').unwrap_or(rest.len());
        } else if rest.starts_with("/*") {
            at += rest.find("*/").map_or(rest.len(), |end| end + 2);
        } else if let Some((open, close)) = opening(source, at) {
            let start = at + open;
            let end = if close == "\"" {
                start + unescaped_quote(&source[start..])
            } else {
                start + source[start..].find(&close).unwrap()
            };
            found.push(Literal {
                file: file.to_owned(),
                line: source[..at].matches('\n').count() + 1,
                text: joined(&source[start..end]),
                helper: helper(&source[..at]),
                after: source[end + close.len()..].chars().take(600).collect(),
            });
            at = end + close.len();
        } else if bytes[at] == b'\'' {
            at += character(rest);
        } else {
            at += rest.chars().next().unwrap().len_utf8();
        }
    }
    found
}

/// The length of the opening quote of a string at `at`, and what closes it.
fn opening(source: &str, at: usize) -> Option<(usize, String)> {
    let rest = &source[at..];
    if rest.starts_with('"') {
        return Some((1, "\"".to_owned()));
    }
    let within_a_word = source[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
    let raw = rest.strip_prefix('r').filter(|_| !within_a_word)?;
    let hashes = raw.len() - raw.trim_start_matches('#').len();
    raw[hashes..]
        .starts_with('"')
        .then(|| (hashes + 2, format!("\"{}", "#".repeat(hashes))))
}

fn unescaped_quote(text: &str) -> usize {
    let mut escaped = false;
    for (at, c) in text.char_indices() {
        match c {
            '\\' if !escaped => escaped = true,
            '"' if !escaped => return at,
            _ => escaped = false,
        }
    }
    text.len()
}

/// The length of the character literal at the start of `rest`, or of its
/// quote alone when it opens a lifetime.
fn character(rest: &str) -> usize {
    let mut chars = rest.char_indices().skip(1);
    match chars.next() {
        Some((_, '\\')) => rest[3..].find('\'').map_or(1, |end| end + 4),
        Some((at, c)) if rest[at + c.len_utf8()..].starts_with('\'') => at + c.len_utf8() + 1,
        _ => 1,
    }
}

/// `text` with each line continuation joined.
fn joined(text: &str) -> String {
    let mut parts = text.split("\\\n");
    let mut all = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        all.push_str(part.trim_start());
    }
    all
}

/// The `renamed` helper whose first argument comes after `before`.
fn helper(before: &str) -> Option<String> {
    let call = before.trim_end().strip_suffix('(')?;
    [
        "advised",
        "advised_for_listed",
        "advised_span",
        "command",
        "command_with",
    ]
    .into_iter()
    .find(|name| {
        call.strip_suffix(name)
            .is_some_and(|rest| !rest.ends_with(|c: char| c.is_alphanumeric() || c == '_'))
    })
    .map(str::to_owned)
}
