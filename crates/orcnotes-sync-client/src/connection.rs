//! Connecting a machine, reading its connection's status, and disconnecting
//! it: the one code the CLI's `orcnotes sync` and the app's Settings › Sync
//! both run (spec FR-012, FR-013).

use crate::{Client, Failure, Hello, INTERACTIVE, ServiceUrl, Timeouts};
use orcnotes_core::clock;
use orcnotes_core::sync::outbox::Backlog;
use orcnotes_core::sync::restored::{self, Restored};
use orcnotes_core::sync::settings::{self, Connection, Disconnect, Files, Machine, Service};
use orcnotes_core::sync::snapshot::Preview;
use orcnotes_core::types::Reason;
use orcnotes_core::{Error, ErrorCode, Result};

/// The prefix every connect token starts with.
pub const CONNECT_PREFIX: &str = "ocs_connect_";

/// A connection just made, the workspaces it shared, the instructions it
/// renumbered, and the backup it took first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connected {
    pub connection: Connection,
    /// The workspaces whose snapshots it recorded to send, by name.
    pub shared: Vec<String>,
    /// The workspaces it shares only once this machine has caught up on the
    /// service, and which take no write until then, by name.
    pub waiting_for_catch_up: Vec<String>,
    /// This machine's own instructions and policies it shared, once.
    pub shared_machine: orcnotes_core::sync::snapshot::MachineShare,
    /// The instructions it gave new numbers, so this machine's global and
    /// harness ones stay out of the numbers synced workspaces use.
    pub renumbered: Vec<orcnotes_core::instruction::Renumbered>,
    /// The copy of the database it took before renumbering.
    pub backup: Option<std::path::PathBuf>,
    /// The copy of the database it took before taking back the unsent writes
    /// a person abandoned (`--abandon-unsent`).
    pub abandon_backup: Option<std::path::PathBuf>,
    /// What this machine had sent this service before that it no longer has,
    /// as after its database was restored from an earlier backup.
    pub restored: Option<Restored>,
}

/// What the person or agent agreed connecting may share and renumber.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Share {
    /// Nothing yet: connecting is refused with `SYNC_SHARE_UNCONFIRMED`
    /// when it would share or renumber anything.
    Unconfirmed,
    /// Everything connecting does, as `--share-workspaces` says after the
    /// refusal listed it.
    Everything,
    /// Exactly what was shown, as Settings › Sync shows it: connecting is
    /// refused when it would share or renumber anything else.
    Shown(Preview),
}

/// Whether a step that would leave a `workspace.delete` unsent to the
/// service this machine leaves goes ahead (workspace-delete FR-014, FR-015).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnsentDeletes {
    /// Refuse it with `SYNC_DELETE_UNSENT`, naming the workspaces.
    Refuse,
    /// Go ahead for the workspaces with these global IDs: a person at a
    /// terminal typed each one's name, and the service keeps them for good
    /// (`--abandon-deletes`). A delete not among them, as one recorded while
    /// the person was typing, is still refused.
    Abandon(Vec<String>),
}

/// Whether a connect goes ahead without what hasn't reached the service
/// this machine was on, or come back from it: a fresh connect that would
/// drop writes to linked workspaces still unsent there (sync-service
/// FR-041), and a paused machine's switch to another service before that
/// service has sent back its writes (the owner's "Settle first"; round 2
/// of #251's review, M-A).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnsentWrites {
    /// Refuse the first with `SYNC_LINKED_UNSENT`, naming the workspaces,
    /// and the second with `SYNC_CONFLICT_PENDING`, counting the writes.
    Refuse,
    /// Go ahead for the linked workspaces with these global IDs, and
    /// without the writes the service hasn't sent back: a person at a
    /// terminal typed each workspace's name, and that service's address
    /// when it hadn't sent some back (`--abandon-unsent`). A write to
    /// another linked workspace, as one recorded while the person was
    /// typing, is still refused, and so is a sync conflict this machine
    /// could settle.
    Abandon(Vec<String>),
}

impl UnsentWrites {
    fn abandoned(&self) -> &[String] {
        match self {
            UnsentWrites::Refuse => &[],
            UnsentWrites::Abandon(gids) => gids,
        }
    }
}

/// The linked workspaces with a write waiting unsent in this machine's
/// outbox, by global ID and name, which a fresh connect would drop, and those
/// with a share only the service this machine was on holds all of
/// ([`orcnotes_core::sync::left::alone`]); none when there's no database.
pub fn unsent_linked(files: &Files) -> Result<Vec<(String, String)>> {
    let database = files.dir().join(orcnotes_core::store::DATABASE_FILE);
    if !database.exists() {
        return Ok(Vec::new());
    }
    let store = orcnotes_core::Store::open(files.dir())?;
    let mut unsent = orcnotes_core::sync::snapshot::linked_unsent(store.connection())?;
    for workspace in orcnotes_core::sync::left::alone(store.connection())? {
        if !unsent.contains(&workspace) {
            unsent.push(workspace);
        }
    }
    Ok(unsent)
}

/// The deletes this machine recorded and hasn't sent: the service they wait
/// for, and the workspaces, by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsent {
    pub service_url: String,
    /// The workspaces, by name.
    pub workspaces: Vec<String>,
    /// Their global IDs, in the same order.
    pub gids: Vec<String>,
}

impl Unsent {
    /// The deletes `unsent` hasn't abandoned, or none.
    fn unconfirmed(self, unsent: &UnsentDeletes) -> Option<Unsent> {
        let confirmed: &[String] = match unsent {
            UnsentDeletes::Refuse => &[],
            UnsentDeletes::Abandon(gids) => gids,
        };
        let (gids, workspaces): (Vec<String>, Vec<String>) = self
            .gids
            .into_iter()
            .zip(self.workspaces)
            .filter(|(gid, _)| !confirmed.contains(gid))
            .unzip();
        (!gids.is_empty()).then_some(Unsent {
            service_url: self.service_url,
            workspaces,
            gids,
        })
    }
}

/// The deletes waiting unsent in this machine's outbox, for the service it
/// is connected to or paused on; none when there's no such service or no
/// database. A workspace the record of deletions doesn't name is given by
/// its global ID.
pub fn unsent_deletes(files: &Files) -> Result<Option<Unsent>> {
    let current = files.read()?;
    let Some(service) = current
        .connection
        .as_ref()
        .or(current
            .last_disconnect
            .as_ref()
            .and_then(|disconnect| disconnect.paused.as_ref()))
        .map(|connection| connection.service.url.clone())
    else {
        return Ok(None);
    };
    let database = files.dir().join(orcnotes_core::store::DATABASE_FILE);
    if !database.exists() {
        return Ok(None);
    }
    let store = orcnotes_core::Store::open(files.dir())?;
    let gids = orcnotes_core::sync::delete::unsent(store.connection())?;
    if gids.is_empty() {
        return Ok(None);
    }
    let record = orcnotes_core::deletion::record(files.dir()).unwrap_or_default();
    let workspaces = gids
        .iter()
        .cloned()
        .map(|gid| {
            record
                .iter()
                .rev()
                .find(|deleted| deleted.gid.as_deref() == Some(gid.as_str()))
                .map_or(gid, |deleted| deleted.workspace.clone())
        })
        .collect();
    Ok(Some(Unsent {
        service_url: service,
        workspaces,
        gids,
    }))
}

/// The step that would leave the deletes on the service for good.
enum Leaving<'a> {
    /// Connecting to the service at `url`, another one; `back` when the
    /// service the deletes wait for would still take them, so going back to
    /// it is the advice.
    Switch { url: &'a str, back: bool },
    /// Connecting again as a machine the admin removed, which the service
    /// takes as a new one.
    NewIdentity,
    /// Disconnecting a connection the admin removed, which leaves sync.
    Leave,
}

/// `SYNC_DELETE_UNSENT`: the step would leave each workspace in `unsent`
/// on its service and that service's other machines for good.
fn deletes_unsent(unsent: &Unsent, leaving: Leaving<'_>) -> Error {
    let names = unsent
        .workspaces
        .iter()
        .map(|name| format!("'{name}'"))
        .collect::<Vec<_>>()
        .join(", ");
    // The facts the app says in its own words (workspace-delete FR-014).
    let (kind, to, can_send) = match &leaving {
        Leaving::Switch { url, back } => ("switch", Some(url.to_string()), *back),
        Leaving::NewIdentity => ("new_identity", Some(unsent.service_url.clone()), false),
        Leaving::Leave => ("leave", None, false),
    };
    let (step, advice, again) = match leaving {
        Leaving::Switch { url, back } => (
            format!("connecting to {url}, another service,"),
            if back {
                format!(
                    "Connect to {} again first, with a new connect token for this machine from its web UI, so the deletes reach it.",
                    unsent.service_url
                )
            } else {
                "The service removed this machine, so they can't be sent.".to_owned()
            },
            format!("orcnotes sync connect {url} --token <connect-token> --abandon-deletes"),
        ),
        Leaving::NewIdentity => (
            format!(
                "connecting again to {}, which removed this machine and takes it back as a new machine,",
                unsent.service_url
            ),
            "The service removed this machine, so they can't be sent.".to_owned(),
            format!(
                "orcnotes sync connect {} --token <connect-token> --abandon-deletes",
                unsent.service_url
            ),
        ),
        Leaving::Leave => (
            "disconnecting a connection the service removed, which leaves sync,".to_owned(),
            "The service removed this machine, so they can't be sent.".to_owned(),
            "orcnotes sync disconnect --reason <text> --abandon-deletes".to_owned(),
        ),
    };
    Error::new(
        ErrorCode::SyncDeleteUnsent,
        format!(
            "the user deleted the workspaces {names} here, but their deletes haven't reached {} yet, and {step} would leave them on it and its other machines for good; nothing was changed. {advice} Only the user can go ahead anyway: don't do it yourself, ask the user whether to run `{again}` in their own terminal",
            unsent.service_url
        ),
    )
    .with_details(serde_json::json!({
        "workspaces": unsent.workspaces,
        "service": unsent.service_url,
        "step": kind,
        "to": to,
        "can_send": can_send,
        "token_used": false,
    }))
}

/// The share's own `SYNC_DELETE_UNSENT`, for a delete recorded after the
/// check before the connect token was taken, as that check would have
/// refused it, naming `before`'s service and the step `leaving`, which the
/// app words its refusal by (workspace-delete FR-014, review of #184). Any
/// other error, or one with no service before, is left as it is.
fn late_unsent(error: Error, before: Option<&Connection>, leaving: Leaving<'_>) -> Error {
    let Some(before) = before.filter(|_| error.code == ErrorCode::SyncDeleteUnsent) else {
        return error;
    };
    let workspaces = error
        .details
        .as_ref()
        .and_then(|details| details["workspaces"].as_array())
        .map(|names| {
            names
                .iter()
                .filter_map(|name| name.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let unsent = Unsent {
        service_url: before.service.url.clone(),
        workspaces,
        gids: Vec::new(),
    };
    deletes_unsent(&unsent, leaving)
}

/// Connects this machine to the service at `url` with a one-time connect
/// token from its web UI: swaps the token for this machine's own, stores
/// that in `sync-token`, readable only by this user, and the service's and
/// this machine's details in `sync.json`.
///
/// Connecting shares every workspace this machine has: it records a
/// snapshot of each to send (decision of 2026-12-01), and renumbers the
/// instructions it must first, after a backup. So it's refused with
/// `SYNC_SHARE_UNCONFIRMED`, listing them, unless `share` says the person
/// or agent agreed ([`Share`]).
///
/// It never leaves a machine connected with nothing shared. The share and
/// the renumbering commit in one transaction, and only then are the
/// settings written: a failure or a crash before the commit leaves this
/// machine as it was; one after leaves it unconnected but keeping the
/// share, so connecting again to the same service shares nothing twice.
/// Either way the connect token is used up, and the error says so.
///
/// Connecting under a new identity, or to another service, drops the writes
/// still unsent to the service this machine was on, so while a
/// `workspace.delete` waits among them it's refused with
/// `SYNC_DELETE_UNSENT`, unless `unsent` abandons them (workspace-delete
/// FR-014, FR-015). Where that can be known before the connect token is
/// taken, it's refused first; a service at the same address that turns out
/// after, and the token is used up: a removed connection is refused before
/// the token is taken, and a paused one only after, by the service's ID, so
/// the same service at another address is never refused. So, while a write
/// to a linked workspace waits among them, it's refused with
/// `SYNC_LINKED_UNSENT`, unless `writes` abandons them (sync-service
/// FR-041): before the token is taken when the connect is surely fresh, a
/// removed connection or one that left sync, and otherwise after.
///
/// A paused machine's connect to another service is refused with
/// `SYNC_CONFLICT_PENDING` while it holds a sync conflict it could settle,
/// or writes the service it's paused on hasn't sent back, unless `writes`
/// abandons those (the owner's "Settle first"; #251's review, rounds 1 and
/// 2): at another address before the token is taken, and at the same
/// address after, once the token shows another service there.
pub fn connect(
    files: &Files,
    url: &str,
    connect_token: &str,
    share: Share,
    unsent: UnsentDeletes,
    writes: UnsentWrites,
) -> Result<Connected> {
    connect_with(
        files,
        url,
        connect_token,
        share,
        unsent,
        writes,
        INTERACTIVE,
    )
}

/// What connecting would share and renumber, from the database in `files`'
/// data folder; nothing when there's no database yet. After a pause it
/// counts only what the paused service doesn't have yet, since connecting
/// again there shares nothing twice; a token for another service finds
/// more than this shows, and the share is refused.
pub fn preview(files: &Files) -> Result<Preview> {
    let database = files.dir().join(orcnotes_core::store::DATABASE_FILE);
    if !database.exists() {
        return Ok(Preview::default());
    }
    let settings = files.read()?;
    let store = orcnotes_core::Store::open(files.dir())?;
    orcnotes_core::sync::snapshot::preview(store.connection(), settings::paused_service(&settings))
}

/// [`connect`] with other time limits.
pub fn connect_with(
    files: &Files,
    url: &str,
    connect_token: &str,
    share: Share,
    unsent: UnsentDeletes,
    writes: UnsentWrites,
    timeouts: Timeouts,
) -> Result<Connected> {
    let url = ServiceUrl::parse(url).map_err(|why| {
        Error::new(
            ErrorCode::SyncUrlNotHttps,
            format!("{why}; nothing was changed"),
        )
    })?;
    let current = files.read()?;
    if let Some(connected) = current
        .connection
        .as_ref()
        .filter(|connected| connected.removed_at.is_none())
    {
        return Err(Error::new(
            ErrorCode::SyncAlreadyConnected,
            format!(
                "this machine is already connected to {} as {}; to connect it again, run `orcnotes sync disconnect --reason <text>` first, then connect",
                connected.service.url, connected.machine.name
            ),
        ));
    }
    let connect_token = connect_token.trim();
    if !connect_token.starts_with(CONNECT_PREFIX) {
        return Err(token_invalid(
            &url,
            &format!(
                "that isn't a connect token, which starts with {CONNECT_PREFIX}; copy the one the web UI showed when you added this machine"
            ),
        ));
    }
    let waiting = unsent_deletes(files)?.and_then(|waiting| waiting.unconfirmed(&unsent));
    // Only a removed connection gets this far: connecting again, the service
    // takes this machine back as a new one, or it's another service.
    if let Some(waiting) = &waiting
        && let Some(removed) = &current.connection
    {
        let leaving = if removed.service.url == url.as_str() {
            Leaving::NewIdentity
        } else {
            Leaving::Switch {
                url: url.as_str(),
                back: false,
            }
        };
        return Err(deletes_unsent(waiting, leaving));
    }
    // A removed connection, or one that left sync, connects afresh
    // whatever the service turns out to be.
    let surely_fresh = current.connection.is_some()
        || current
            .last_disconnect
            .as_ref()
            .is_some_and(|disconnect| disconnect.paused.is_none());
    let database = files.dir().join(orcnotes_core::store::DATABASE_FILE);
    // Connecting to another service is refused while this paused machine
    // holds a sync conflict it could settle, or a write the service it was
    // on hasn't sent back, so the agent settles there first (the owner's
    // "Settle first", 2026-12-16). Another address is checked before the
    // token is used; it may be the same service moved, which only the token
    // tells (round 2 of #251's review, L2). A removed machine can't send a
    // settle to the service that removed it, so, as one that left sync, it
    // connects with its conflicts becoming ones from the earlier service
    // (round 2, L4).
    let paused = current
        .connection
        .is_none()
        .then(|| {
            current
                .last_disconnect
                .as_ref()
                .and_then(|disconnect| disconnect.paused.as_ref())
        })
        .flatten();
    if let Some(paused) = paused
        && paused.service.url != url.as_str()
    {
        let holding = before_switch(&database, &writes)?;
        if !holding.is_empty() {
            return Err(orcnotes_core::sync::conflicts::settle_first(
                &holding,
                &paused.service.url,
                url.as_str(),
            ));
        }
    }
    if surely_fresh && database.exists() {
        let store = orcnotes_core::Store::open(files.dir())?;
        orcnotes_core::sync::snapshot::refuse_linked_unsent(
            store.connection(),
            writes.abandoned(),
        )?;
        // Another service at the same address is known only once the token
        // is used, and the share itself refuses it then.
        let was = match &current.connection {
            Some(removed) => Some(&removed.service.url),
            None => current
                .last_disconnect
                .as_ref()
                .map(|last| &last.service_url),
        };
        if was.is_some_and(|was| was != url.as_str()) {
            orcnotes_core::sync::snapshot::refuse_alone(store.connection(), writes.abandoned())?;
        }
    }
    let planned = preview(files)?;
    let nothing = planned.workspaces.is_empty()
        && planned.machine.is_empty()
        && planned.renumbered.is_empty();
    let shown = match &share {
        Share::Everything => None,
        Share::Unconfirmed if nothing => None,
        Share::Unconfirmed => return Err(unconfirmed(&url, &planned, None)),
        Share::Shown(shown) if *shown == planned => Some(shown),
        Share::Shown(shown) => return Err(unconfirmed(&url, &planned, Some(shown))),
    };
    let client = Client::new(&url, timeouts);
    let connected = client
        .connect(connect_token)
        .map_err(|failure| connect_failed(&url, failure))?;
    let mut connection = Connection {
        service: Service {
            url: url.as_str().to_owned(),
            id: connected.service.id,
        },
        machine: Machine {
            id: connected.machine.id,
            name: connected.machine.name,
            slot: connected.machine.slot,
            version: None,
        },
        machines: machines(&connected.machines),
        connected_at: clock::now(),
        arrived_at: None,
        removed_at: None,
        machines_seq: Some(connected.service.last_seq),
    };
    // The share and the renumbering commit first, and the settings are
    // written only after, so a failure or a crash in between leaves this
    // machine unconnected, never connected with nothing shared; the next
    // connect to this service finds the share made and shares nothing twice.
    // A machine with no database has nothing to share, and connecting never
    // creates one.
    let backlog = backlog(&current, &connection);
    let before = current.connection.as_ref().or(current
        .last_disconnect
        .as_ref()
        .and_then(|disconnect| disconnect.paused.as_ref()));
    // Still on the same service, as after a pause, or back on the one it
    // left sync from, this machine stays where it came to it, as its copies
    // do (rounds 16 and 17 of #268's review).
    if let Some(stay) = current.stay()
        && stay.service_id == connection.service.id
    {
        connection.arrived_at = Some(stay.arrived_at);
    }
    let leaving = || {
        if before.is_some_and(|before| before.service.id != connection.service.id) {
            Leaving::Switch {
                url: url.as_str(),
                back: true,
            }
        } else {
            Leaving::NewIdentity
        }
    };
    // Another service at the same address is known only now that the
    // token is used (round 2 of #251's review, M-B).
    if let Some(paused) = paused
        && paused.service.id != connection.service.id
        && paused.service.url == url.as_str()
    {
        let holding = before_switch(&database, &writes).map_err(|error| {
            used_up(
                &url,
                &error,
                "this machine is still not connected, with nothing shared or renumbered",
            )
        })?;
        if !holding.is_empty() {
            return Err(orcnotes_core::sync::conflicts::service_replaced(
                &holding,
                url.as_str(),
            ));
        }
    }
    if let Some(waiting) = &waiting
        && backlog == Backlog::Fresh
    {
        return Err(used_up(
            &url,
            &deletes_unsent(waiting, leaving()),
            "this machine is still not connected, with nothing shared or renumbered",
        ));
    }
    let shared = if database.exists() {
        orcnotes_core::Store::open(files.dir()).and_then(|mut store| {
            orcnotes_core::sync::snapshot::share_all_abandoning(
                &mut store,
                &connection.service.id,
                settings::writer_of(&connection),
                shown,
                &backlog,
                match &unsent {
                    UnsentDeletes::Refuse => &[],
                    UnsentDeletes::Abandon(gids) => gids,
                },
                writes.abandoned(),
            )
        })
    } else {
        Ok(Default::default())
    };
    let shared = match shared {
        Ok(shared) => shared,
        Err(error) => {
            return Err(used_up(
                &url,
                &late_unsent(error, before, leaving()),
                "this machine is still not connected, with nothing shared or renumbered",
            ));
        }
    };
    // The token first, so there is never a connection without one.
    let stored = files.write_token(&connected.token).and_then(|()| {
        files.write(&settings::Settings {
            connection: Some(connection.clone()),
            last_disconnect: current.last_disconnect.clone(),
        })
    });
    if let Err(error) = stored {
        let _ = files.remove_token();
        let _ = files.write(&current);
        let kept = if shared.workspaces.is_empty() && shared.renumbered.is_empty() {
            "this machine is still not connected"
        } else {
            "this machine is still not connected, but it keeps what it shared and renumbered, so connecting again to this service shares nothing twice"
        };
        return Err(used_up(&url, &error, kept));
    }
    // The other machines' copies follow what a new identity shares, so what
    // this machine lost since its earlier one sent it is said now.
    let back = current
        .stay()
        .is_some_and(|stay| stay.service_id == connection.service.id);
    let restored = if backlog == Backlog::Fresh && database.exists() {
        compare_earlier(files, &connection, back, timeouts)?
    } else {
        None
    };
    Ok(Connected {
        connection,
        restored,
        shared: shared.workspaces,
        waiting_for_catch_up: shared.due,
        shared_machine: shared.machine,
        renumbered: shared.renumbered,
        backup: shared.backup,
        abandon_backup: shared.abandon_backup,
    })
}

/// What this machine had sent under its earlier identities on the service it
/// just connected to that it no longer has. `back` when it was on that
/// service last, which a restored database may not know. A comparison the
/// service didn't answer is left to the next `sync now`.
fn compare_earlier(
    files: &Files,
    connection: &Connection,
    back: bool,
    timeouts: Timeouts,
) -> Result<Option<Restored>> {
    let mut store = orcnotes_core::Store::open(files.dir())?;
    let former = orcnotes_core::sync::identity::former_on(
        store.connection(),
        &connection.service.id,
        &connection.machine.id,
    )?;
    if former.is_empty() && !back || restored::links_any(store.connection())? {
        return Ok(None);
    }
    store.write(restored::compare_later)?;
    let _ = crate::restored::compare_earlier(files, timeouts);
    restored::take_unsaid(&mut store)
}

/// What holds a switch from the service this machine is paused on, in the
/// database at `database`: the conflicts it could settle, and, unless a
/// person abandons them (`--abandon-unsent`, the route when that service is
/// gone), its writes that service hasn't sent back.
fn before_switch(
    database: &std::path::Path,
    writes: &UnsentWrites,
) -> Result<orcnotes_core::sync::conflicts::BeforeSwitch> {
    if !database.exists() {
        return Ok(Default::default());
    }
    let dir = database.parent().unwrap_or(database);
    let mut holding =
        orcnotes_core::Store::open(dir)?.read(orcnotes_core::sync::conflicts::before_switch)?;
    if matches!(writes, UnsentWrites::Abandon(_)) {
        holding.unreturned = Default::default();
    }
    Ok(holding)
}

/// What becomes of the operations this machine recorded since it was last
/// connected (owner decision "Disconnecting is a pause"): the same machine
/// on the same service keeps them to send. Anything else is a fresh first
/// connect ([`Backlog::Fresh`]): another service (issue #84), a machine
/// that left sync by disconnecting after the admin removed it, or one the
/// admin removed and added again, which gives it a new identity (issue
/// #83's ruling).
fn backlog(current: &settings::Settings, now: &Connection) -> Backlog {
    let before = current.connection.as_ref().or(current
        .last_disconnect
        .as_ref()
        .and_then(|disconnect| disconnect.paused.as_ref()));
    match before {
        None if current.last_disconnect.is_some() => Backlog::Fresh,
        None => Backlog::Keep,
        Some(before) if before.service.id != now.service.id => Backlog::Fresh,
        Some(before) if before.machine.id == now.machine.id => Backlog::Keep,
        Some(_) => Backlog::Fresh,
    }
}

/// The error of a connect that failed after the service took the connect
/// token, which is used up: `why`, what this machine is left as, and what to
/// do.
fn used_up(url: &ServiceUrl, error: &Error, left: &str) -> Error {
    // A delete or a linked workspace's write still unsent needs the user's
    // say before any new token, so the advice to make one and connect again
    // is left out.
    let unsent = matches!(
        error.code,
        ErrorCode::SyncDeleteUnsent | ErrorCode::SyncLinkedUnsent
    );
    let again = if unsent {
        String::new()
    } else {
        format!(
            ". Make a new connect token for this machine on the service's Machines page ({}/machines) and connect again",
            url.as_str()
        )
    };
    let used = Error::new(
        error.code,
        format!(
            "connecting failed after the service took the connect token, so that token is used up, and {left}: {}{again}",
            error.message
        ),
    );
    match &error.details {
        Some(details) => {
            let mut details = details.clone();
            // An unsent delete's refusal says the token went, so the app asks
            // for a new one before it goes ahead (review round 1 of #167).
            if unsent && let Some(object) = details.as_object_mut() {
                object.insert("token_used".to_owned(), serde_json::Value::Bool(true));
            }
            used.with_details(details)
        }
        None => used,
    }
}

/// The refusal of a connect that would share or renumber what the person
/// or agent wasn't shown, or hasn't agreed to.
fn unconfirmed(url: &ServiceUrl, planned: &Preview, shown: Option<&Preview>) -> Error {
    let mut parts = Vec::new();
    if !planned.workspaces.is_empty() {
        parts.push(format!(
            "shares every workspace on this machine with the sync service at {}, once, with every entry, session, log line, and their history: {}",
            url.as_str(),
            planned.workspaces.join(", ")
        ));
    }
    if !planned.machine.is_empty() {
        let mut own = planned.machine.instructions.clone();
        own.extend(
            planned
                .machine
                .friction_policies
                .iter()
                .map(|policy| format!("the global friction policy {policy}")),
        );
        parts.push(format!(
            "shares this machine's global and harness instructions and global friction policies, once, for other machines to show read-only; they still apply only here: {}",
            own.join(", ")
        ));
    }
    if !planned.renumbered.is_empty() {
        let moves: Vec<String> = planned
            .renumbered
            .iter()
            .map(|moved| format!("{} to {}", moved.from, moved.to))
            .collect();
        parts.push(format!(
            "first renumbers these instructions, so this machine's global and harness ones stay out of the numbers synced workspaces use: {}",
            moves.join(", ")
        ));
    }
    let what = parts.join("; it ");
    let message = match shown {
        Some(_) => format!(
            "what connecting would do has changed since it was shown: it {what}; look at it again, then connect; nothing was changed"
        ),
        None => format!(
            "connecting {what}; show the user all of it, and only with their say run `orcnotes sync connect {} --token <connect-token> --share-workspaces`; nothing was changed",
            url.as_str()
        ),
    };
    Error::new(ErrorCode::SyncShareUnconfirmed, message).with_details(serde_json::json!({
        "workspaces": planned.workspaces,
        "machine": planned.machine,
        "renumbered": planned.renumbered,
    }))
}

fn token_invalid(url: &ServiceUrl, why: &str) -> Error {
    Error::new(
        ErrorCode::SyncTokenInvalid,
        format!(
            "{why}. Make a new connect token for this machine on the service's Machines page ({}/machines) and run `orcnotes sync connect {} --token <connect-token>` with it; nothing was changed",
            url.as_str(),
            url.as_str()
        ),
    )
}

fn connect_failed(url: &ServiceUrl, failure: Failure) -> Error {
    match failure {
        Failure::Refused { code, retried, .. } if code == "CONNECT_TOKEN_INVALID" => {
            let why = if retried {
                "the service refused the connect token after a proxy dropped the first try, which may have used it up"
            } else {
                "the service refused the connect token: it was already used, replaced by a newer one, more than an hour old, or its machine was removed"
            };
            token_invalid(url, why)
        }
        Failure::Unreachable(why) => unreachable(url, &why),
        other => unreachable(url, &other.to_string()),
    }
}

fn unreachable(url: &ServiceUrl, why: &str) -> Error {
    Error::new(
        ErrorCode::SyncServiceUnreachable,
        format!(
            "couldn't connect to the sync service at {}: {why}. Check the address, and that {}/healthz answers ok; nothing was changed or queued",
            url.as_str(),
            url.as_str()
        ),
    )
}

/// Saves `views`, the machines the service just listed, with `seq`, the
/// service's last operation when it listed them, if known, to this
/// machine's connection in `sync.json`, when they changed: any sync call
/// that gets the list keeps it current, so what reads it never waits for
/// `sync status` (review round 2 of PR #142, M1). Only a connection to
/// `service` as `machine`, the one the list came on, is changed, so a list
/// from a connection since replaced never lands on the new one (review
/// round 3, N2).
pub fn save_machines(
    files: &Files,
    service: &str,
    machine: &str,
    views: &[crate::MachineView],
    seq: Option<i64>,
) -> Result<()> {
    let current = files.read()?;
    let Some(mut connection) = current.connection.clone() else {
        return Ok(());
    };
    if connection.service.id != service || connection.machine.id != machine {
        return Ok(());
    }
    let listed = machines(views);
    let seq = seq.or(connection.machines_seq);
    if connection.machines == listed && connection.machines_seq == seq {
        return Ok(());
    }
    connection.machines = listed;
    connection.machines_seq = seq;
    files.write(&settings::Settings {
        connection: Some(connection),
        last_disconnect: current.last_disconnect,
    })
}

fn machines(views: &[crate::MachineView]) -> Vec<Machine> {
    views
        .iter()
        .map(|view| Machine {
            id: view.id.clone(),
            name: view.name.clone(),
            slot: view.slot,
            version: view.version.clone(),
        })
        .collect()
}

/// What `sync status` found.
// Made once per status read, so the variants' sizes don't matter.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Not connected, with the last disconnect if there was one.
    NotConnected(Option<Disconnect>),
    /// Connected, with what the service said when asked.
    Connected {
        connection: Connection,
        reach: Reach,
    },
}

/// What the service said when `sync status` asked it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    /// It answered, with every machine's status.
    Answered(Hello),
    /// It didn't answer: the reason.
    Unreachable(String),
    /// The admin removed this machine.
    Removed,
    /// It no longer knows this machine's token, which a newer connect of
    /// this machine replaced.
    TokenReplaced,
    /// It answered with another error.
    Refused { code: String, message: String },
}

/// Reads this machine's connection and asks the service for every
/// machine's status. A service that doesn't answer isn't an error; one that
/// says the machine was removed marks it removed, so writes refuse until it
/// disconnects or connects again.
pub fn status(files: &Files) -> Result<Status> {
    status_with(files, INTERACTIVE)
}

/// [`status`] with other time limits.
pub fn status_with(files: &Files, timeouts: Timeouts) -> Result<Status> {
    let current = files.read()?;
    let Some(mut connection) = current.connection.clone() else {
        return Ok(Status::NotConnected(current.last_disconnect));
    };
    let Some(token) = files.token()? else {
        return Ok(Status::Connected {
            connection,
            reach: Reach::TokenReplaced,
        });
    };
    let reach = match ServiceUrl::parse(&connection.service.url) {
        Err(why) => Reach::Unreachable(why),
        Ok(url) => match Client::new(&url, timeouts).hello(&token) {
            Ok(hello) => {
                connection.machines = machines(&hello.machines);
                connection.machines_seq = Some(hello.service.last_seq);
                Reach::Answered(hello)
            }
            Err(Failure::Unreachable(why)) => Reach::Unreachable(why),
            Err(Failure::Refused { code, .. }) if code == "MACHINE_REMOVED" => {
                if connection.removed_at.is_none() {
                    connection.removed_at = Some(clock::now());
                }
                Reach::Removed
            }
            Err(Failure::Refused { code, .. }) if code == "TOKEN_INVALID" => Reach::TokenReplaced,
            Err(Failure::Refused { code, message, .. }) => Reach::Refused { code, message },
            Err(Failure::Invalid(why)) => Reach::Unreachable(why),
        },
    };
    if current.connection.as_ref() != Some(&connection) {
        files.write(&settings::Settings {
            connection: Some(connection.clone()),
            last_disconnect: current.last_disconnect,
        })?;
    }
    Ok(Status::Connected { connection, reach })
}

/// Records that the service removed this machine, as the app's sync worker
/// learns it from the stream.
pub fn mark_removed(files: &Files) -> Result<()> {
    let mut current = files.read()?;
    if let Some(connection) = current.connection.as_mut()
        && connection.removed_at.is_none()
    {
        connection.removed_at = Some(clock::now());
        files.write(&current)?;
    }
    Ok(())
}

/// Disconnects this machine: forgets its token and the service's address,
/// keeping when and why for `sync status`. It reaches no network, so it
/// works offline and on a machine the admin removed. It pauses the
/// connection, which the machine keeps writing as, except one the admin
/// removed: disconnecting that one leaves sync, so the machine records
/// nothing and numbers as one that never connected, since the service has
/// freed its slot (issue #83's ruling).
///
/// Leaving drops the deletes still unsent to the service, so while one
/// waits it's refused with `SYNC_DELETE_UNSENT`, unless `unsent` abandons
/// them (workspace-delete FR-015).
pub fn disconnect(files: &Files, reason: &str, unsent: UnsentDeletes) -> Result<Disconnect> {
    let reason = Reason::new(reason, "reason")?;
    let current = files.read()?;
    let Some(connection) = current.connection else {
        // A token left by a connect that couldn't finish goes too.
        files.remove_token()?;
        return Err(Error::new(
            ErrorCode::NoChange,
            "this machine isn't connected to a sync service, so there's nothing to disconnect",
        ));
    };
    if connection.removed_at.is_some()
        && let Some(waiting) =
            unsent_deletes(files)?.and_then(|waiting| waiting.unconfirmed(&unsent))
    {
        return Err(deletes_unsent(&waiting, Leaving::Leave));
    }
    let disconnect = Disconnect {
        at: clock::now(),
        reason: reason.as_str().to_owned(),
        service_url: connection.service.url.clone(),
        machine_name: connection.machine.name.clone(),
        // Left, the machine keeps its copies, and so its stay on the
        // service for when it connects there again (round 17 of #268's
        // review).
        left: connection.removed_at.is_some().then(|| settings::Stay {
            service_id: connection.service.id.clone(),
            arrived_at: connection.arrived().to_owned(),
        }),
        paused: connection.removed_at.is_none().then_some(connection),
    };
    // A machine that leaves sync gets no snapshot on its service any more,
    // so none of its workspaces waits for one (#251's review, L2); a paused
    // one still gets it when it connects again. Here, so the app's
    // disconnect does it too (round 2, L3). In the same write it keeps each
    // linked workspace as the service has it, so what it writes there from
    // now on reaches the others once it joins that service again (issue
    // #285).
    if disconnect.paused.is_none()
        && files
            .dir()
            .join(orcnotes_core::store::DATABASE_FILE)
            .exists()
    {
        orcnotes_core::Store::open(files.dir())?.write_unscoped(|tx| {
            orcnotes_core::sync::left::keep(tx)?;
            orcnotes_core::sync::awaiting::clear_all(tx)
        })?;
    }
    files.remove_token()?;
    files.write(&settings::Settings {
        connection: None,
        last_disconnect: Some(disconnect.clone()),
    })?;
    Ok(disconnect)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data folder of its own under the system's temporary folder,
    /// removed when it goes.
    struct Folder(std::path::PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn folder(name: &str) -> Folder {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "orcnotes-save-machines-{name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }

    fn machine(id: &str, name: &str, slot: u8) -> Machine {
        Machine {
            id: id.to_owned(),
            name: name.to_owned(),
            slot,
            version: None,
        }
    }

    fn view(id: &str, name: &str) -> crate::MachineView {
        crate::MachineView {
            id: id.to_owned(),
            name: name.to_owned(),
            slot: 2,
            version: None,
            status: "live".to_owned(),
            last_seen: None,
            this: false,
        }
    }

    /// This machine, `pc`, connected to the service `service-a`, knowing
    /// only itself.
    fn connected(dir: &std::path::Path) -> Files {
        let files = Files::in_dir(dir);
        files
            .write(&settings::Settings {
                connection: Some(Connection {
                    service: settings::Service {
                        url: "https://sync.example".to_owned(),
                        id: "service-a".to_owned(),
                    },
                    machine: machine("pc", "pc", 1),
                    machines: vec![machine("pc", "pc", 1)],
                    connected_at: "2026-12-07T10:00:00.000Z".to_owned(),
                    arrived_at: None,
                    removed_at: None,
                    machines_seq: Some(4),
                }),
                last_disconnect: None,
            })
            .unwrap();
        files
    }

    // Round 2 of #251's review, L3: the desktop disconnects through here
    // too, so the waits end here, not in the CLI.
    #[test]
    fn given_a_removed_machine_with_a_workspace_awaiting_a_snapshot_when_it_disconnects_then_none_waits()
     {
        let dir = folder("leave-awaiting");
        let files = connected(&dir.0);
        let mut settings = files.read().unwrap();
        if let Some(connection) = settings.connection.as_mut() {
            connection.removed_at = Some("2026-12-07T11:00:00.000Z".to_owned());
        }
        files.write(&settings).unwrap();
        let mut store = orcnotes_core::Store::open(&dir.0).unwrap();
        store
            .write_unscoped(|conn| {
                orcnotes_core::sync::awaiting::record(
                    conn,
                    &orcnotes_core::sync::awaiting::Awaiting {
                        workspace: "w-1".to_owned(),
                        machine: Some("mac".to_owned()),
                        snapshot: None,
                        prior: None,
                    },
                )
            })
            .unwrap();

        disconnect(&files, "Removed from sync.", UnsentDeletes::Refuse).unwrap();

        let waiting = store
            .read(|conn| orcnotes_core::sync::awaiting::of(conn, "w-1"))
            .unwrap();
        assert_eq!(waiting, None);
    }

    /// The share's own refusal of a delete recorded after the connect's
    /// check, as the core words it.
    fn core_refusal() -> Error {
        Error::new(ErrorCode::SyncDeleteUnsent, "the user deleted…").with_details(
            serde_json::json!({
                "workspaces": ["doomed"],
                "service": null,
                "step": "connect",
                "to": null,
                "can_send": false,
                "token_used": false,
            }),
        )
    }

    // Review of #184, L5: the app words the refusal by its step and service.
    #[test]
    fn given_the_shares_own_refusal_when_switching_services_then_it_names_the_step_and_service() {
        let dir = folder("late-unsent");
        let before = connected(&dir.0).connection().unwrap().unwrap();

        let error = late_unsent(
            core_refusal(),
            Some(&before),
            Leaving::Switch {
                url: "https://other.example",
                back: true,
            },
        );

        let details = error.details.unwrap();
        assert_eq!(
            (
                &details["step"],
                &details["service"],
                &details["to"],
                &details["workspaces"]
            ),
            (
                &serde_json::json!("switch"),
                &serde_json::json!("https://sync.example"),
                &serde_json::json!("https://other.example"),
                &serde_json::json!(["doomed"])
            )
        );
    }

    // Review round 3 of PR #142, N2: a list that came on another connection
    // never lands on this one.
    #[test]
    fn given_a_list_from_another_service_when_it_is_saved_then_the_connection_is_unchanged() {
        let dir = folder("other-service");
        let files = connected(&dir.0);

        save_machines(&files, "service-b", "pc", &[view("mac", "mac")], Some(9)).unwrap();

        let connection = files.connection().unwrap().unwrap();
        assert_eq!(
            (connection.machines.len(), connection.machines_seq),
            (1, Some(4))
        );
    }

    #[test]
    fn given_a_list_for_another_machine_when_it_is_saved_then_the_connection_is_unchanged() {
        let dir = folder("other-machine");
        let files = connected(&dir.0);

        save_machines(
            &files,
            "service-a",
            "laptop",
            &[view("mac", "mac")],
            Some(9),
        )
        .unwrap();

        let connection = files.connection().unwrap().unwrap();
        assert_eq!(
            (connection.machines.len(), connection.machines_seq),
            (1, Some(4))
        );
    }

    #[test]
    fn given_a_list_on_this_connection_when_it_is_saved_then_it_and_its_seq_are_kept() {
        let dir = folder("this-connection");
        let files = connected(&dir.0);

        save_machines(&files, "service-a", "pc", &[view("mac", "mac")], Some(9)).unwrap();

        let connection = files.connection().unwrap().unwrap();
        assert_eq!(
            (connection.machines, connection.machines_seq),
            (vec![machine("mac", "mac", 2)], Some(9))
        );
    }
}
