//! The sync service, started in process on a random loopback port with a
//! temporary data folder and a secret made at runtime, for the tests of
//! `orcnotes sync` (sync-service AC-012, NFR-001).

use orcnotes_sync_server::config::{self, Config};
use orcnotes_sync_server::{Options, Running, secrets};
use std::sync::Arc;
use tempfile::TempDir;

pub struct SyncService {
    runtime: tokio::runtime::Runtime,
    running: Option<Running>,
    data: TempDir,
}

impl SyncService {
    pub fn start() -> SyncService {
        SyncService::start_with_clock(Arc::new(orcnotes_sync_server::clock::SystemClock))
    }

    /// [`SyncService::start`] with a clock `behind` the system's.
    pub fn start_behind(behind: std::time::Duration) -> SyncService {
        let clock = orcnotes_sync_server::clock::ShiftedClock::default();
        clock.advance(-time::Duration::try_from(behind).unwrap());
        SyncService::start_with_clock(Arc::new(clock))
    }

    fn start_with_clock(clock: Arc<dyn orcnotes_sync_server::clock::Clock>) -> SyncService {
        let data = TempDir::new().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let secret = secrets::random_hex();
        let data_dir = data.path().display().to_string();
        let config = Config::from_env(|name| match name {
            config::ADMIN_SECRET => Some(secret.clone()),
            config::PUBLIC_URL => Some("http://127.0.0.1:8080".to_owned()),
            config::DATA_DIR => Some(data_dir.clone()),
            config::BIND => Some("127.0.0.1".to_owned()),
            _ => None,
        })
        .unwrap();
        let config = Config { port: 0, ..config };
        let options = Options {
            log: Arc::new(|_: &str| {}),
            clock,
            ..Options::default()
        };
        let running = runtime
            .block_on(orcnotes_sync_server::start(config, options))
            .unwrap();
        SyncService {
            runtime,
            running: Some(running),
            data,
        }
    }

    fn running(&self) -> &Running {
        self.running.as_ref().unwrap()
    }

    /// The service's address, plain HTTP on loopback.
    pub fn url(&self) -> String {
        format!("http://{}", self.running().addr)
    }

    /// Adds a machine, as the web UI does, and returns its ID and its
    /// connect token.
    pub fn add_machine(&self, name: &str) -> (String, String) {
        let now = time::OffsetDateTime::now_utc();
        let (machine, token) = self
            .running()
            .state
            .store
            .add_machine(name, now)
            .unwrap()
            .unwrap();
        (machine.uid, token)
    }

    /// Issues a new connect token for a machine, as the web UI does.
    pub fn new_token(&self, uid: &str) -> String {
        let now = time::OffsetDateTime::now_utc();
        let (_, token) = self
            .running()
            .state
            .store
            .issue_connect_token(uid, now)
            .unwrap()
            .unwrap();
        token
    }

    /// Removes a machine, as the web UI does.
    pub fn remove(&self, uid: &str) {
        let now = time::OffsetDateTime::now_utc();
        self.running()
            .state
            .store
            .remove_machine(uid, now)
            .unwrap()
            .unwrap();
    }

    /// The workspace names the service shows, as its web UI lists them.
    pub fn workspace_names(&self) -> Vec<String> {
        self.running()
            .state
            .store
            .workspace_counts()
            .unwrap()
            .into_iter()
            .map(|count| count.name)
            .collect()
    }

    /// The last operation's `seq` the service holds, 0 before the first.
    pub fn last_seq(&self) -> i64 {
        self.running().state.store.last_seq().unwrap()
    }

    /// Drops every operation after `seq`, as restoring a backup taken then
    /// does: the numbering starts again after `seq` too.
    pub fn lose_operations_after(&self, seq: i64) {
        self.running()
            .state
            .store
            .execute_for_tests(&format!(
                "DELETE FROM operations WHERE seq > {seq};
                 UPDATE sqlite_sequence SET seq = {seq} WHERE name = 'operations';
                 UPDATE machines SET cursor = MIN(cursor, {seq});"
            ))
            .unwrap();
    }

    /// Backs the service's database up to `file`, as its nightly backup does.
    pub fn back_up(&self, file: &std::path::Path) {
        self.execute(&format!("VACUUM INTO '{}'", file.display()));
    }

    /// Puts back what the service's database held when it was backed up to
    /// `file`: every row of every table.
    pub fn restore(&self, file: &std::path::Path) {
        let backup = rusqlite::Connection::open(file).unwrap();
        let tables: Vec<String> = backup
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let put_back = tables.iter().map(|table| {
            format!(
                "DELETE FROM main.{table}; INSERT INTO main.{table} SELECT * FROM backup.{table};"
            )
        });
        self.execute(&format!(
            "PRAGMA foreign_keys = OFF; ATTACH '{}' AS backup; BEGIN; {} COMMIT;
             DETACH backup; PRAGMA foreign_keys = ON;",
            file.display(),
            put_back.collect::<String>()
        ));
    }

    /// Runs `sql` on the service's database, as a test that injects
    /// operations does.
    pub fn execute(&self, sql: &str) {
        self.running().state.store.execute_for_tests(sql).unwrap();
    }

    /// The service's database file, for a test that reads every table.
    pub fn database(&self) -> std::path::PathBuf {
        self.data.path().join(orcnotes_sync_server::store::DB_FILE)
    }

    /// Stops the service, so it no longer answers.
    pub fn stop(&mut self) {
        if let Some(running) = self.running.take() {
            self.runtime.block_on(running.stop()).unwrap();
        }
    }
}

impl Drop for SyncService {
    fn drop(&mut self) {
        self.stop();
    }
}
