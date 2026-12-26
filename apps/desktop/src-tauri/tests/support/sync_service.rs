//! The sync service, started in process on a random loopback port with a
//! temporary data folder and a secret made at runtime, for the tests of
//! the app's sync worker and commands (sync-service FR-013, NFR-001).

use orcnotes_sync_server::config::{self, Config};
use orcnotes_sync_server::{Options, Running, secrets};
use std::sync::Arc;
use tempfile::TempDir;

pub struct SyncService {
    runtime: tokio::runtime::Runtime,
    running: Option<Running>,
    _data: TempDir,
    /// The lines the service logged, one a request.
    log: Arc<std::sync::Mutex<Vec<String>>>,
}

impl SyncService {
    pub fn start() -> SyncService {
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
        // Keep-alives every 200 ms, so a worker reading the stream notices a
        // disconnect at once.
        let log = Arc::new(std::sync::Mutex::new(Vec::new()));
        let logged = Arc::clone(&log);
        let options = Options {
            log: Arc::new(move |line: &str| logged.lock().unwrap().push(line.to_owned())),
            keep_alive: std::time::Duration::from_millis(200),
            ..Options::default()
        };
        let running = runtime
            .block_on(orcnotes_sync_server::start(config, options))
            .unwrap();
        SyncService {
            runtime,
            running: Some(running),
            _data: data,
            log,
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
        // The web UI's add tells every live stream, so this does too.
        self.running().state.live.notify();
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

    /// Stores, as if the machine `uid` sent it, a snapshot of a workspace
    /// named `name` made on a machine of its own, and wakes every stream:
    /// the workspace's global ID.
    pub fn send_snapshot_as(&self, uid: &str, name: &str) -> String {
        self.send_snapshot_as_next(uid, name, 1)
    }

    /// [`SyncService::send_snapshot_as`], as the machine's `machine_seq`th
    /// operation.
    pub fn send_snapshot_as_next(&self, uid: &str, name: &str, machine_seq: i64) -> String {
        let (envelope, gid) = snapshot_envelope(uid, name, machine_seq);
        let state = &self.running().state;
        let machine = state.store.live_machine(uid).unwrap().unwrap();
        let op =
            orcnotes_sync_server::ops::read(&serde_json::to_value(envelope).unwrap(), uid).unwrap();
        state
            .store
            .store_ops(&machine, &[op], time::OffsetDateTime::now_utc())
            .unwrap()
            .unwrap();
        state.live.notify_ops();
        gid
    }

    /// [`SyncService::send_snapshot_as_next`], without waking any stream,
    /// so the service's last seq runs ahead of what streams have relayed.
    pub fn store_snapshot_quietly(&self, uid: &str, name: &str, machine_seq: i64) {
        let (envelope, _) = snapshot_envelope(uid, name, machine_seq);
        let state = &self.running().state;
        let machine = state.store.live_machine(uid).unwrap().unwrap();
        let op =
            orcnotes_sync_server::ops::read(&serde_json::to_value(envelope).unwrap(), uid).unwrap();
        state
            .store
            .store_ops(&machine, &[op], time::OffsetDateTime::now_utc())
            .unwrap()
            .unwrap();
    }

    /// Stores, as if the machine `uid` sent it, a snapshot of a workspace
    /// named `name` that `change` alters, as a newer Orc Notes might write
    /// it: stored as is, past the service's checks, and every stream woken.
    pub fn inject_as(
        &self,
        uid: &str,
        name: &str,
        machine_seq: i64,
        change: impl FnOnce(&mut serde_json::Value),
    ) {
        let (envelope, _) = snapshot_envelope(uid, name, machine_seq);
        let mut envelope = serde_json::to_value(envelope).unwrap();
        change(&mut envelope);
        let text = envelope.to_string().replace('\'', "''");
        let op = envelope["op"].as_str().unwrap();
        let kind = envelope["kind"].as_str().unwrap_or("unknown");
        let state = &self.running().state;
        state
            .store
            .execute_for_tests(&format!(
                "INSERT INTO operations
                   (op, machine_id, machine_seq, workspace, kind, envelope, size, received_at)
                 SELECT '{op}', id, {machine_seq}, NULL, '{kind}', '{text}', {size},
                        '2026-12-04T10:00:00.000Z'
                   FROM machines WHERE uid = '{uid}'",
                size = text.len()
            ))
            .unwrap();
        state.live.notify_ops();
    }
}

/// A snapshot, as the machine `uid` would send it as its `machine_seq`th
/// operation, of a workspace named `name` made on a machine of its own, and
/// the workspace's global ID.
fn snapshot_envelope(
    uid: &str,
    name: &str,
    machine_seq: i64,
) -> (orcnotes_core::sync::operation::Envelope, String) {
    {
        use orcnotes_core::sync::operation::{
            BODY_VERSION, Body, ENVELOPE_VERSION, Envelope, Operation, Writer,
        };
        let theirs = TempDir::new().unwrap();
        let mut store = orcnotes_core::Store::open(theirs.path()).unwrap();
        let workspace = store
            .write(|tx| {
                orcnotes_core::workspace::init(
                    tx,
                    &orcnotes_core::detect::Locator::Named(name.to_owned()),
                    None,
                    &orcnotes_core::workspace::InitSource::Empty,
                )
            })
            .unwrap();
        let snapshot = store
            .read(|tx| orcnotes_core::sync::snapshot::take(tx, workspace.id))
            .unwrap();
        let gid = snapshot.workspace_gid().unwrap().to_owned();
        let envelope = Envelope {
            v: ENVELOPE_VERSION,
            op: orcnotes_core::sync::scope::new_gid(),
            machine: uid.to_owned(),
            machine_seq,
            workspace: Some(gid.clone()),
            schema: orcnotes_core::schema::SCHEMA_VERSION,
            written_by: orcnotes_core::VERSION.to_owned(),
            written_at: orcnotes_core::clock::system_now(),
            base_seq: 0,
            operation: Operation::WorkspaceSnapshot(Body {
                scrubbed: None,
                v: BODY_VERSION,
                session: None,
                carry_out: Vec::new(),
                args: snapshot,
                new: Default::default(),
                writer: Writer {
                    name: "omarchy".to_owned(),
                    slot: 2,
                    known: Vec::new(),
                },
                expect: Default::default(),
                effects: Default::default(),
            }),
        };
        (envelope, gid)
    }
}

impl SyncService {
    /// The service's database file, for a test that reads what it holds.
    pub fn database(&self) -> std::path::PathBuf {
        self._data.path().join(orcnotes_sync_server::store::DB_FILE)
    }

    /// Changes the service's database behind its back.
    pub fn execute(&self, sql: &str) {
        self.running().state.store.execute_for_tests(sql).unwrap();
    }

    /// The last operation's `seq` the service holds.
    pub fn last_seq(&self) -> i64 {
        self.running().state.store.last_seq().unwrap()
    }

    /// How many times the machine `uid` reported its cursor.
    pub fn reports_by(&self, uid: &str) -> usize {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter(|line| line.contains("POST /v1/cursor") && line.contains(uid))
            .count()
    }

    /// The cursor the machine `uid` last reported.
    pub fn cursor_of(&self, uid: &str) -> i64 {
        self.running()
            .state
            .store
            .live_machine(uid)
            .unwrap()
            .unwrap()
            .cursor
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

    /// Removes a machine and closes its live streams, as the web UI's
    /// remove does.
    pub fn remove_and_close(&self, uid: &str) {
        let now = time::OffsetDateTime::now_utc();
        let state = &self.running().state;
        let removed = state.store.remove_machine(uid, now).unwrap().unwrap();
        state.live.close_machine(removed.id);
        state.live.notify();
    }

    /// Whether the service holds a live stream for the machine.
    pub fn is_live(&self, uid: &str) -> bool {
        let state = &self.running().state;
        let machine = state.store.live_machine(uid).unwrap().unwrap();
        state.live.is_live(machine.id)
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
