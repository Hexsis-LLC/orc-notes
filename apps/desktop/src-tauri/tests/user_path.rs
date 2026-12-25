//! The person's PATH on Windows (ADR 0032): the installer's one entry goes in
//! and comes out, and nothing else in the value changes. Every value here is
//! made up; `scripts/release/try-windows-installer.sh` checks the real
//! registry, on a runner that's thrown away.

use orcnotes_desktop::user_path::{Step, Stored, edited, is_installed, joined};
use std::ffi::OsString;

const FOLDER: &str = r"C:\Users\Sam\AppData\Local\Orc Notes";

/// Each way the person could have written the folder themselves.
const WRITTEN: [&str; 9] = [
    r"C:\Users\Sam\AppData\Local\Orc Notes",
    r"C:\Users\Sam\AppData\Local\Orc Notes\",
    r"c:\users\sam\appdata\local\ORC NOTES",
    r#""C:\Users\Sam\AppData\Local\Orc Notes""#,
    r#""C:\Users\Sam\AppData\Local\Orc Notes\""#,
    r"%LOCALAPPDATA%\Orc Notes",
    r"%LocalAppData%\orc notes\",
    r#""%LOCALAPPDATA%\Orc Notes""#,
    r"%USERPROFILE%\AppData\Local\Orc Notes",
];

fn variable(name: &str) -> Option<String> {
    match name.to_uppercase().as_str() {
        "USERPROFILE" => Some(r"C:\Users\Sam".to_owned()),
        "LOCALAPPDATA" => Some(r"C:\Users\Sam\AppData\Local".to_owned()),
        _ => None,
    }
}

fn expand_sz(text: &str) -> Stored {
    Stored {
        text: text.to_owned(),
        expands: true,
    }
}

fn sz(text: &str) -> Stored {
    Stored {
        text: text.to_owned(),
        expands: false,
    }
}

fn add(stored: &Stored) -> Option<Stored> {
    edited(Some(stored), Step::Add, FOLDER, variable).unwrap()
}

fn remove(stored: &Stored) -> Option<Stored> {
    edited(Some(stored), Step::Remove, FOLDER, variable).unwrap()
}

/// A PATH of over 8,000 characters, far more than the 1,024 an NSIS string
/// holds, with what an edit could spoil: unexpanded variables, a quoted entry,
/// an empty one, a repeated one, and a folder whose name starts as Orc Notes'
/// does.
fn long() -> String {
    let mut entries = vec![
        r"%USERPROFILE%\bin".to_owned(),
        r#""C:\Program Files\Some Tool\""#.to_owned(),
        String::new(),
        r"%NOT_SET%\bin".to_owned(),
        r"C:\Users\Sam\AppData\Local\Orc Notes Extra".to_owned(),
    ];
    entries.extend((0..300).map(|n| format!(r"C:\Tools\Größe {n:03}\bin\x64")));
    entries.push(r"%USERPROFILE%\bin".to_owned());
    entries.join(";")
}

mod given_a_path_over_8000_characters_without_the_folder {
    use super::*;

    #[test]
    fn then_it_is_that_long() {
        assert!(long().chars().count() > 8000, "{}", long().chars().count());
    }

    #[test]
    fn when_the_folder_is_added_then_it_follows_the_whole_value_as_it_was() {
        assert_eq!(
            add(&expand_sz(&long())),
            Some(expand_sz(&format!("{};{FOLDER}", long())))
        );
    }

    #[test]
    fn when_the_folder_is_added_and_removed_then_the_value_is_what_it_was() {
        let added = add(&expand_sz(&long())).unwrap();
        assert_eq!(remove(&added), Some(expand_sz(&long())));
    }

    #[test]
    fn when_the_folder_is_removed_then_nothing_changes() {
        assert_eq!(remove(&expand_sz(&long())), None);
    }
}

mod given_a_path_that_has_the_folder_written_by_hand {
    use super::*;

    /// The folder as `written`, in the middle of a long PATH.
    fn with(written: &str) -> Stored {
        expand_sz(&format!(r"C:\first;{written};{}", long()))
    }

    #[test]
    fn when_the_folder_is_added_then_nothing_changes_however_it_is_written() {
        let changed: Vec<&str> = WRITTEN
            .into_iter()
            .filter(|written| add(&with(written)).is_some())
            .collect();
        assert_eq!(changed, Vec::<&str>::new());
    }

    #[test]
    fn when_the_folder_is_removed_then_only_it_goes_however_it_is_written() {
        let rest = Some(expand_sz(&format!(r"C:\first;{}", long())));
        let wrong: Vec<&str> = WRITTEN
            .into_iter()
            .filter(|written| remove(&with(written)) != rest)
            .collect();
        assert_eq!(wrong, Vec::<&str>::new());
    }
}

mod given_a_path_that_ends_in_a_semicolon {
    use super::*;

    const VALUE: &str = r"C:\first;C:\second;";

    #[test]
    fn when_the_folder_is_added_then_no_empty_entry_comes_before_it() {
        assert_eq!(
            add(&expand_sz(VALUE)),
            Some(expand_sz(&format!("{VALUE}{FOLDER};")))
        );
    }

    #[test]
    fn when_the_folder_is_added_and_removed_then_the_value_is_what_it_was() {
        let added = add(&expand_sz(VALUE)).unwrap();
        assert_eq!(remove(&added), Some(expand_sz(VALUE)));
    }
}

mod given_a_path_windows_does_not_expand {
    use super::*;

    #[test]
    fn when_the_folder_is_added_then_the_value_keeps_its_type() {
        assert_eq!(
            add(&sz(r"C:\first")),
            Some(sz(&format!(r"C:\first;{FOLDER}")))
        );
    }

    #[test]
    fn when_the_folder_is_removed_then_the_value_keeps_its_type() {
        assert_eq!(
            remove(&sz(&format!(r"{FOLDER};C:\first"))),
            Some(sz(r"C:\first"))
        );
    }

    // Windows looks for a folder named `%LOCALAPPDATA%` there, so nothing
    // finds the CLI through that entry.
    #[test]
    fn when_the_folder_is_there_only_as_a_variable_then_adding_it_still_puts_it_last() {
        const VALUE: &str = r"C:\first;%LOCALAPPDATA%\Orc Notes";
        assert_eq!(add(&sz(VALUE)), Some(sz(&format!("{VALUE};{FOLDER}"))));
    }

    #[test]
    fn when_the_folder_is_there_as_a_variable_then_removing_it_takes_that_out() {
        assert_eq!(
            remove(&sz(r"C:\first;%LOCALAPPDATA%\Orc Notes")),
            Some(sz(r"C:\first"))
        );
    }
}

/// In quotes, `;` is part of a folder's name, so the folder's text there is
/// part of another entry.
mod given_a_path_with_one_pair_of_quotes_round_more_than_the_folder {
    use super::*;

    const VALUES: [&str; 2] = [
        r#""C:\Tools;C:\Users\Sam\AppData\Local\Orc Notes";C:\next"#,
        r#""C:\Tools;C:\Users\Sam\AppData\Local\Orc Notes;C:\more";C:\next"#,
    ];

    #[test]
    fn when_the_folder_is_removed_then_nothing_changes() {
        assert_eq!(VALUES.map(|value| remove(&expand_sz(value))), [None, None]);
    }

    #[test]
    fn when_the_folder_is_added_and_removed_then_the_value_is_what_it_was() {
        assert_eq!(
            VALUES.map(|value| remove(&add(&expand_sz(value)).unwrap())),
            VALUES.map(|value| Some(expand_sz(value)))
        );
    }
}

#[test]
fn given_a_path_with_a_quote_that_never_closes_when_the_folder_after_it_is_added_then_nothing_changes()
 {
    assert_eq!(add(&expand_sz(&format!(r#"C:\odd";{FOLDER}"#))), None);
}

mod given_an_empty_path {
    use super::*;

    #[test]
    fn when_the_folder_is_added_then_it_is_the_only_entry() {
        assert_eq!(add(&sz("")), Some(sz(FOLDER)));
    }

    #[test]
    fn when_the_folder_is_removed_then_nothing_changes() {
        assert_eq!(remove(&sz("")), None);
    }
}

mod given_a_person_with_no_path_of_their_own {
    use super::*;

    #[test]
    fn when_the_folder_is_added_then_the_new_value_has_windows_own_type_for_path() {
        assert_eq!(
            edited(None, Step::Add, FOLDER, variable),
            Ok(Some(expand_sz(FOLDER)))
        );
    }

    #[test]
    fn when_the_folder_is_removed_then_no_value_is_made() {
        assert_eq!(edited(None, Step::Remove, FOLDER, variable), Ok(None));
    }
}

// Windows would read `D:\a;b` as two folders, and `%b%` as a variable.
#[test]
fn given_a_folder_path_cannot_hold_when_it_is_added_then_it_fails_rather_than_finding_nothing_to_change()
 {
    let failed = [r"D:\a;b\Orc Notes", r"D:\%b%\Orc Notes"]
        .map(|folder| edited(Some(&expand_sz(r"C:\first")), Step::Add, folder, variable).is_err());
    assert_eq!(failed, [true, true]);
}

mod given_a_registry_value_s_utf_16 {
    use super::*;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn when_it_ends_with_a_nul_then_the_text_leaves_it_out() {
        assert_eq!(
            Stored::from_wide(&wide("C:\\Größe\0"), false),
            Some(sz(r"C:\Größe"))
        );
    }

    #[test]
    fn when_a_nul_splits_it_then_it_is_not_a_path_to_edit() {
        assert_eq!(Stored::from_wide(&wide("C:\\a\0C:\\b\0"), true), None);
    }

    #[test]
    fn when_it_is_not_valid_utf_16_then_it_is_not_a_path_to_edit() {
        assert_eq!(Stored::from_wide(&[0x43, 0xd800, 0x3a, 0], true), None);
    }
}

mod given_the_machine_s_path_and_the_person_s {
    use super::*;

    #[test]
    fn when_both_are_joined_then_the_machine_s_comes_first_and_both_are_expanded() {
        assert_eq!(
            joined(
                Some(&expand_sz(r"C:\Windows")),
                Some(&expand_sz(r"%USERPROFILE%\bin;%LOCALAPPDATA%\Orc Notes")),
                variable
            ),
            format!(r"C:\Windows;C:\Users\Sam\bin;{FOLDER}")
        );
    }

    #[test]
    fn when_the_person_has_none_then_it_is_the_machine_s() {
        assert_eq!(
            joined(Some(&expand_sz(r"C:\Windows")), None, variable),
            r"C:\Windows"
        );
    }

    #[test]
    fn when_a_value_is_of_the_type_windows_does_not_expand_then_it_stays_as_written() {
        assert_eq!(
            joined(None, Some(&sz(r"%USERPROFILE%\bin")), variable),
            r"%USERPROFILE%\bin"
        );
    }
}

mod given_the_app_s_command_line {
    use super::*;

    fn step(args: &[&str]) -> Option<Step> {
        Step::from_args(
            std::iter::once("orcnotes-desktop.exe")
                .chain(args.iter().copied())
                .map(OsString::from),
        )
    }

    #[test]
    fn when_the_installer_s_flag_is_alone_then_it_names_the_step() {
        assert_eq!(
            [step(&["--add-to-path"]), step(&["--remove-from-path"])],
            [Some(Step::Add), Some(Step::Remove)]
        );
    }

    // An `orcnotes://` link starts the app with text someone else wrote.
    #[test]
    fn when_the_flag_comes_with_a_link_then_the_app_starts_as_usual() {
        assert_eq!(step(&["orcnotes://app/update", "--remove-from-path"]), None);
    }

    #[test]
    fn when_there_are_no_arguments_then_the_app_starts_as_usual() {
        assert_eq!(step(&[]), None);
    }
}

#[test]
fn given_a_build_folder_with_no_uninstaller_then_it_is_not_an_installed_app() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("orcnotes-desktop.exe"), "").unwrap();
    assert!(!is_installed(folder.path()));
}
