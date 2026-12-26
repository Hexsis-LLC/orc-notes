//! How the tests end or hold a process at one point, as a kill or another
//! process does. A release build does neither.

/// Ends the process at `point`, with nothing closed or cleaned up, as a kill
/// does, when `ORCNOTES_TEST_END_AT` names it. At the point
/// `ORCNOTES_TEST_WAIT_AT` names it creates the file
/// `ORCNOTES_TEST_WAIT_FILE` names instead, and goes on once the test deletes
/// it. Only a debug build, as the tests run, reads them.
#[doc(hidden)]
pub fn end_here_in_a_test(point: &str) {
    #[cfg(debug_assertions)]
    {
        let named = |name| std::env::var(name).is_ok_and(|at| at == point);
        if named("ORCNOTES_TEST_END_AT") {
            std::process::exit(ENDED_IN_A_TEST);
        }
        if named("ORCNOTES_TEST_WAIT_AT")
            && let Some(file) =
                std::env::var_os("ORCNOTES_TEST_WAIT_FILE").map(std::path::PathBuf::from)
        {
            let _ = std::fs::write(&file, "");
            while file.exists() {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    }
    let _ = point;
}

/// The exit code of a process [`end_here_in_a_test`] ended.
#[doc(hidden)]
pub const ENDED_IN_A_TEST: i32 = 86;
