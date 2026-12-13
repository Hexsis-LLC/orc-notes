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
    prune(&folder, keep, &target)?;
    Ok(target)
}

/// The name of the backup written before an upgrade from schema
/// `version`, at `stamp` (`YYYY-MM-DDTHHMMSSZ`): among the nightly backups,
/// in date order, so it is pruned with them.
pub fn before_upgrade_name(stamp: &str, version: i64) -> String {
    format!("{PREFIX}{stamp}-before-v{version}{SUFFIX}")
}

/// The backups in `folder`, nightly and before upgrades, oldest first by
/// when each was taken.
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
    backups.sort_by_key(|path| (taken_at(path), path.clone()));
    Ok(backups)
}

/// When the backup at `path` was taken, as `YYYY-MM-DDTHHMMSSZ`, from its
/// name: a nightly one at 03:00 UTC on its date, and one before an upgrade
/// at the time its name holds.
fn taken_at(path: &Path) -> String {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let stamp = name
        .strip_prefix(PREFIX)
        .and_then(|rest| rest.strip_suffix(SUFFIX))
        .unwrap_or_default();
    match stamp.split_once("-before-v") {
        Some((at, _)) => at.to_owned(),
        None => format!("{stamp}T030000Z"),
    }
}

/// Deletes the oldest backups past the newest `keep`, never `written`, the
/// one just taken.
fn prune(folder: &Path, keep: usize, written: &Path) -> Result<(), StoreError> {
    let backups: Vec<PathBuf> = list(folder)?
        .into_iter()
        .filter(|path| path != written)
        .collect();
    let extra = backups.len().saturating_sub(keep.saturating_sub(1));
    for old in &backups[..extra] {
        std::fs::remove_file(old)
            .map_err(|error| StoreError(format!("couldn't delete {}: {error}", old.display())))?;
    }
    Ok(())
}
