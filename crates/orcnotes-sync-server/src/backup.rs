//! Nightly backups: `VACUUM INTO backups/orcnotes-sync-<date>.db` in the data
//! folder at 03:00 UTC, keeping the newest few, with the backups taken
//! before an upgrade, which age out with them.

use crate::store::{Store, StoreError};
use std::path::{Path, PathBuf};
use time::{Duration, OffsetDateTime, Time};

/// The backups folder inside the data folder.
pub const FOLDER: &str = "backups";
const PREFIX: &str = "orcnotes-sync-";
const SUFFIX: &str = ".db";
/// When the nightly backup runs, in UTC.
pub const AT: Time = time::macros::time!(03:00);

/// The next nightly run strictly after `now`.
pub fn next_run(now: OffsetDateTime) -> OffsetDateTime {
    let now = now.to_offset(time::UtcOffset::UTC);
    let today = now.replace_time(AT);
    if today > now {
        today
    } else {
        today + Duration::DAY
    }
}

/// Writes today's backup and keeps the newest `keep`, deleting older ones.
/// Returns the backup's path. A second run on the same date replaces it.
pub fn run(
    store: &Store,
    data_dir: &Path,
    keep: usize,
    now: OffsetDateTime,
) -> Result<PathBuf, StoreError> {
    let folder = data_dir.join(FOLDER);
    std::fs::create_dir_all(&folder)
        .map_err(|error| StoreError(format!("couldn't create {}: {error}", folder.display())))?;
    let date = now
        .to_offset(time::UtcOffset::UTC)
        .format(time::macros::format_description!("[year]-[month]-[day]"))
        .expect("a UTC date formats");
    let target = folder.join(format!("{PREFIX}{date}{SUFFIX}"));
    let partial = folder.join(format!(".{PREFIX}{date}{SUFFIX}.partial"));
    let _ = std::fs::remove_file(&partial);
    store.backup_into(&partial)?;
    std::fs::rename(&partial, &target)
        .map_err(|error| StoreError(format!("couldn't move the backup into place: {error}")))?;
    prune(&folder, keep)?;
    Ok(target)
}

/// The name of the backup written before an upgrade from schema
/// `version`, at `stamp` (`YYYY-MM-DDTHHMMSSZ`): among the nightly backups,
/// in date order, so it is pruned with them.
pub fn before_upgrade_name(stamp: &str, version: i64) -> String {
    format!("{PREFIX}{stamp}-before-v{version}{SUFFIX}")
}

/// The nightly backups in `folder`, oldest first. Their names hold their
/// dates, so name order is date order.
pub fn list(folder: &Path) -> Result<Vec<PathBuf>, StoreError> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(StoreError(format!(
                "couldn't read {}: {error}",
                folder.display()
            )));
        }
    };
    let mut backups: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(PREFIX) && name.ends_with(SUFFIX))
        })
        .collect();
    backups.sort();
    Ok(backups)
}

fn prune(folder: &Path, keep: usize) -> Result<(), StoreError> {
    let backups = list(folder)?;
    let extra = backups.len().saturating_sub(keep);
    for old in &backups[..extra] {
        std::fs::remove_file(old)
            .map_err(|error| StoreError(format!("couldn't delete {}: {error}", old.display())))?;
    }
    Ok(())
}
