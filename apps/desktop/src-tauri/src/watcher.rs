//! Live updates (ADR 0008, FR-019, NFR-004): a background thread polls
//! SQLite's `data_version` on its own read-only connection every 250 ms and
//! calls back when another connection committed, or when the database
//! appeared, changed state, or was replaced: deleted, or another file renamed
//! over it. Each tick costs one `data_version` query and one `stat` while the
//! database is ready.
//!
//! It also reads the sync settings, `sync.json` and `sync-token`, on each
//! tick, and calls back when what they hold changed, so the sync worker
//! follows a connect or a disconnect made with the CLI (sync-service
//! FR-013). They're a few hundred bytes.
//!
//! It reads the update settings, `settings.json`, the same way, so the
//! sidebar and Settings follow `orcnotes update checks` run from the CLI.
//!
//! And it looks at every other machine's read-only copy in
//! `sync/machines/` the same way, so a view of another machine's work
//! follows as the sync worker applies its operations (sync-service
//! FR-030).

use orcnotes_core::read_only::{self, DatabaseState, FileIdentity, Opened, ReadOnlyStore};
use std::path::PathBuf;
use std::thread::JoinHandle;
use std::time::Duration;

/// How often the watcher looks.
pub const INTERVAL: Duration = Duration::from_millis(250);

/// What the watcher last saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Seen {
    /// A ready database: its `data_version`, and which file it is, since a
    /// new connection's `data_version` can equal the old one's.
    Ready(i64, Option<FileIdentity>),
    Unavailable(DatabaseState, Option<i64>),
}

/// One poller over a data folder.
pub struct Watcher {
    dir: PathBuf,
    store: Option<ReadOnlyStore>,
    seen: Option<Seen>,
    settings: Option<u64>,
    update_settings: Option<u64>,
}

impl Watcher {
    pub fn new(dir: impl Into<PathBuf>) -> Watcher {
        Watcher {
            dir: dir.into(),
            store: None,
            seen: None,
            settings: None,
            update_settings: None,
        }
    }

    /// Reads the sync settings once, and gives what they hold now when it
    /// changed since the last look, as [`crate::sync::settings_held`] sums
    /// it up. The first look only records what's there.
    pub fn poll_settings(&mut self) -> Option<u64> {
        let now = crate::sync::settings_held(&self.dir);
        let before = self.settings.replace(now);
        before.filter(|before| *before != now).map(|_| now)
    }

    /// Reads the update settings once, and says whether they changed since
    /// the last look. The first look only records what's there.
    pub fn poll_update_settings(&mut self) -> bool {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        std::fs::read(orcnotes_core::updates::settings_path(&self.dir))
            .ok()
            .hash(&mut hasher);
        let now = hasher.finish();
        self.update_settings
            .replace(now)
            .is_some_and(|before| before != now)
    }

    /// What the database looks like now, reopening when it isn't open.
    fn look(&mut self) -> Option<Seen> {
        // A connection keeps reading the file it opened: a replaced or deleted
        // file needs a new look.
        if self.store.as_ref().is_some_and(|store| !store.is_current()) {
            self.store = None;
        }
        if let Some(store) = &self.store {
            match store.data_version() {
                Ok(version) => return Some(Seen::Ready(version, store.file())),
                Err(_) => self.store = None,
            }
        }
        match read_only::open(&self.dir).ok()? {
            Opened::Ready(store) => {
                let version = store.data_version().ok()?;
                let file = store.file();
                self.store = Some(store);
                Some(Seen::Ready(version, file))
            }
            Opened::Unavailable(status) => {
                Some(Seen::Unavailable(status.state, status.schema_version))
            }
        }
    }

    /// Looks once, and says whether anything changed since the last look.
    /// The first look only records what's there.
    pub fn poll(&mut self) -> bool {
        let now = self.look();
        let changed = self.seen.is_some() && now != self.seen;
        if changed && matches!(now, Some(Seen::Ready(..))) {
            // A commit may have migrated the schema: check it on the next look.
            if let Some(store) = &self.store
                && store
                    .connection()
                    .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                    .is_ok_and(|version| !read_only::readable(version))
            {
                self.store = None;
            }
        }
        if now.is_some() {
            self.seen = now;
        }
        changed
    }
}

/// The watchers over every other machine's read-only copy.
#[derive(Default)]
pub struct Copies {
    watchers: std::collections::BTreeMap<PathBuf, Watcher>,
}

impl Copies {
    /// Looks at every copy in the data folder `dir` once, and says whether
    /// any changed, appeared, or went since the last look. The first look
    /// at a copy only records what's there.
    pub fn poll(&mut self, dir: &std::path::Path) -> bool {
        let found: Vec<PathBuf> = std::fs::read_dir(orcnotes::copies::copies_dir(dir))
            .map(|entries| {
                entries
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| path.is_dir())
                    .collect()
            })
            .unwrap_or_default();
        let before = self.watchers.len();
        self.watchers.retain(|path, _| found.contains(path));
        let mut changed = self.watchers.len() != before;
        for path in found {
            let watcher = self
                .watchers
                .entry(path.clone())
                .or_insert_with(|| Watcher::new(path));
            changed |= watcher.poll();
        }
        changed
    }
}

/// Starts the watcher thread, calling `on_change` after each change to the
/// database, `on_settings` with what the sync settings hold after each
/// change to them, and `on_update_settings` after each change to the update
/// settings.
pub fn spawn(
    dir: PathBuf,
    on_change: impl Fn() + Send + 'static,
    on_settings: impl Fn(u64) + Send + 'static,
    on_update_settings: impl Fn() + Send + 'static,
) -> JoinHandle<()> {
    std::thread::Builder::new()
        .name("orcnotes-watcher".to_owned())
        .spawn(move || {
            let mut watcher = Watcher::new(dir.clone());
            let mut copies = Copies::default();
            loop {
                let copied = copies.poll(&dir);
                if watcher.poll() || copied {
                    on_change();
                }
                if let Some(held) = watcher.poll_settings() {
                    on_settings(held);
                }
                if watcher.poll_update_settings() {
                    on_update_settings();
                }
                std::thread::sleep(INTERVAL);
            }
        })
        .expect("the watcher thread starts")
}
