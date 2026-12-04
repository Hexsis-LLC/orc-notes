//! The live streams machines hold open: which machines are Live, the limits
//! on streams, closing a removed machine's streams, and the signals that tell
//! every stream the machines changed or new operations arrived.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::{broadcast, watch};

/// Streams one machine may hold open at once.
pub const PER_MACHINE: usize = 4;
/// Streams the service holds open at once.
pub const IN_ALL: usize = 64;

/// Why a stream couldn't open.
#[derive(Debug, PartialEq, Eq)]
pub enum OpenError {
    MachineLimit,
    ServiceLimit,
}

/// Each machine's open streams, by stream ID, with the sender that closes each.
type Streams = HashMap<i64, Vec<(u64, watch::Sender<bool>)>>;

pub struct Live {
    streams: Mutex<Streams>,
    next_id: AtomicU64,
    changes: broadcast::Sender<()>,
    ops: broadcast::Sender<()>,
}

impl Default for Live {
    fn default() -> Self {
        Live {
            streams: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            changes: broadcast::channel(64).0,
            ops: broadcast::channel(64).0,
        }
    }
}

impl Live {
    /// Opens a stream for `machine_id`. The returned guard closes it when
    /// dropped. Signals a change when the machine goes live.
    pub fn open(self: &Arc<Self>, machine_id: i64) -> Result<StreamGuard, OpenError> {
        let (sender, closed) = watch::channel(false);
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let went_live = {
            let mut streams = self.streams.lock().expect("live lock");
            let total: usize = streams.values().map(Vec::len).sum();
            let mine = streams.get(&machine_id).map(Vec::len).unwrap_or(0);
            if mine >= PER_MACHINE {
                return Err(OpenError::MachineLimit);
            }
            if total >= IN_ALL {
                return Err(OpenError::ServiceLimit);
            }
            streams.entry(machine_id).or_default().push((id, sender));
            mine == 0
        };
        if went_live {
            self.notify();
        }
        Ok(StreamGuard {
            live: Arc::clone(self),
            machine_id,
            id,
            closed,
        })
    }

    /// Whether the machine holds a stream open.
    pub fn is_live(&self, machine_id: i64) -> bool {
        self.streams
            .lock()
            .expect("live lock")
            .get(&machine_id)
            .is_some_and(|list| !list.is_empty())
    }

    /// Closes every stream the machine holds, as when it's removed.
    pub fn close_machine(&self, machine_id: i64) {
        let streams = self.streams.lock().expect("live lock");
        if let Some(list) = streams.get(&machine_id) {
            for (_, sender) in list {
                let _ = sender.send(true);
            }
        }
    }

    /// A receiver that wakes when the machines change.
    pub fn subscribe(&self) -> broadcast::Receiver<()> {
        self.changes.subscribe()
    }

    /// Tells every stream the machines changed.
    pub fn notify(&self) {
        let _ = self.changes.send(());
    }

    /// A receiver that wakes when new operations are stored.
    pub fn subscribe_ops(&self) -> broadcast::Receiver<()> {
        self.ops.subscribe()
    }

    /// Tells every stream new operations were stored.
    pub fn notify_ops(&self) {
        let _ = self.ops.send(());
    }

    fn release(&self, machine_id: i64, id: u64) {
        let went_quiet = {
            let mut streams = self.streams.lock().expect("live lock");
            let Some(list) = streams.get_mut(&machine_id) else {
                return;
            };
            list.retain(|(stream, _)| *stream != id);
            let empty = list.is_empty();
            if empty {
                streams.remove(&machine_id);
            }
            empty
        };
        if went_quiet {
            self.notify();
        }
    }
}

/// One open stream. Dropping it closes the stream's place in the count.
pub struct StreamGuard {
    live: Arc<Live>,
    machine_id: i64,
    id: u64,
    /// Becomes `true` when the service closes the stream, as when its machine
    /// is removed.
    pub closed: watch::Receiver<bool>,
}

impl Drop for StreamGuard {
    fn drop(&mut self) {
        self.live.release(self.machine_id, self.id);
    }
}
