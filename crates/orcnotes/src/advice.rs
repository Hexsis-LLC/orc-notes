//! Commands a refusal advises, printed so a shell runs them as printed.

use orcnotes_core::names;
use orcnotes_core::renamed::shell_quote;

/// `orcnotes` with `words` as its arguments, each one shell word.
pub fn command(words: impl IntoIterator<Item = String>) -> String {
    std::iter::once(names::CLI.to_owned())
        .chain(words.into_iter().map(|word| shell_word(&word)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `word` as one shell word: as it is when no shell reads anything in it, as
/// in most names, flags, and references, or quoted.
fn shell_word(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:=@,+%".contains(c));
    if plain {
        word.to_owned()
    } else {
        shell_quote(word)
    }
}

#[cfg(all(test, unix))]
mod tests {
    /// A real shell reads each word back, so a printed command gets the
    /// arguments it was given (#403).
    #[test]
    fn given_words_a_shell_reads_when_they_are_printed_then_a_shell_gives_them_back() {
        let words = [
            "Ana's Mac",
            "R&D; (done) *?",
            "orcnotes://mac@repo/entries?session=s1&status=doing",
            "$HOME `id` \"x\" \\",
            "",
            "~",
            "#1",
            "--reason=a b",
        ];
        let printed: Vec<String> = words.iter().map(|word| super::shell_word(word)).collect();

        let read = std::process::Command::new("sh")
            .args(["-c", &format!("printf '%s\\n' {}", printed.join(" "))])
            .output()
            .unwrap();

        assert_eq!(
            String::from_utf8(read.stdout).unwrap(),
            format!("{}\n", words.join("\n"))
        );
    }
}
