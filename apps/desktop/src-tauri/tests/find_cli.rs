//! Where Settings finds the CLI on Windows, without a shell: PATH's folders
//! first, then the app's own folder, since the installer puts the CLI there
//! even when that folder is missing from PATH (windows-release FR-011).

use orcnotes_desktop::versions::find_cli;
use std::path::{Path, PathBuf};

const NAME: &str = "orcnotes.exe";

/// A folder that holds a CLI.
fn with_cli() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join(NAME), "").unwrap();
    folder
}

fn find(path: &[&Path], beside: &Path) -> Option<(PathBuf, bool)> {
    find_cli(path.iter().map(|it| it.to_path_buf()), Some(beside), NAME)
}

#[test]
fn given_a_cli_on_path_and_one_beside_the_app_then_path_s_is_found() {
    let (on_path, beside) = (with_cli(), with_cli());
    assert_eq!(
        find(&[on_path.path()], beside.path()),
        Some((on_path.path().join(NAME), true))
    );
}

#[test]
fn given_a_cli_only_beside_the_app_then_it_is_found_off_path() {
    let (empty, beside) = (tempfile::tempdir().unwrap(), with_cli());
    assert_eq!(
        find(&[empty.path()], beside.path()),
        Some((beside.path().join(NAME), false))
    );
}

#[test]
fn given_no_cli_in_either_place_then_none_is_found() {
    let (empty, app) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    assert_eq!(find(&[empty.path()], app.path()), None);
}

// An empty or relative entry would name whatever folder the app was started
// in.
#[test]
fn given_a_relative_folder_on_path_then_it_is_passed_over() {
    let beside = with_cli();
    assert_eq!(
        find(&[Path::new("")], beside.path()),
        Some((beside.path().join(NAME), false))
    );
}
