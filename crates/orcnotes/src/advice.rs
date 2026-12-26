//! The command an agent ran, as a refusal gives it back with a change, such
//! as a workspace's new name.

use orcnotes_core::names;
use orcnotes_core::renamed::shell_word;

/// `orcnotes` with `words` as its arguments, each one shell word.
pub fn command(words: impl IntoIterator<Item = String>) -> String {
    std::iter::once(names::CLI.to_owned())
        .chain(words.into_iter().map(|word| shell_word(&word)))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(all(test, unix))]
mod tests {
    /// A real shell, where `orcnotes` is a function that prints its arguments
    /// (#403).
    #[test]
    fn given_words_a_shell_reads_when_a_shell_runs_the_command_then_it_gets_them_back() {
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
        let command = super::command(words.map(str::to_owned));

        let read = std::process::Command::new("sh")
            .args([
                "-c",
                &format!("orcnotes() {{ printf '%s\\n' \"$@\"; }}; {command}"),
            ])
            .output()
            .unwrap();

        assert_eq!(
            String::from_utf8(read.stdout).unwrap(),
            format!("{}\n", words.join("\n"))
        );
    }
}
