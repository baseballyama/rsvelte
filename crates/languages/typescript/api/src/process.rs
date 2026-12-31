//! The checker processes this process runs, which a host that exits ends together.

use std::collections::BTreeMap;
use std::process::Child;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

static RUNNING: Mutex<Running> = Mutex::new(Running {
    ended: false,
    children: BTreeMap::new(),
});

struct Running {
    /// No checker may start any more.
    ended: bool,
    /// The checkers by their process ids.
    children: BTreeMap<u32, Arc<Mutex<Child>>>,
}

/// A checker process, which ends when this drops.
#[derive(Debug)]
pub(crate) struct Process {
    id: u32,
    child: Arc<Mutex<Child>>,
}

impl Process {
    /// Keeps `child`, or ends it after [`end_sessions`].
    pub(crate) fn new(child: Child) -> Result<Self, String> {
        let process = Self {
            id: child.id(),
            child: Arc::new(Mutex::new(child)),
        };
        let mut running = lock(&RUNNING);
        if running.ended {
            drop(running);
            return Err("the type checker was stopped".to_owned());
        }
        (running.children).insert(process.id, Arc::clone(&process.child));
        drop(running);
        Ok(process)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // Before the wait, after which another process can get the id.
        lock(&RUNNING).children.remove(&self.id);
        let mut child = lock(&self.child);
        // Best effort: the checker exits when its input closes; a kill covers one that hangs.
        drop(child.kill());
        drop(child.wait());
    }
}

/// Ends every session of this process for good: a request that waits fails, and so does each new
/// session. For a host that exits while a check runs, so that the check returns and cleans up.
pub fn end_sessions() {
    let mut running = lock(&RUNNING);
    running.ended = true;
    for child in running.children.values() {
        // Best effort, as when a session drops, which also waits for the process.
        drop(lock(child).kill());
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
