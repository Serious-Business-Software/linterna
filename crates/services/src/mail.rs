use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Messages from platform code that wait for the engine, a queue for each service. Any thread may put one in, so a
/// platform callback never waits for a tick.
#[derive(Debug, Default)]
pub struct Mail(Mutex<BTreeMap<String, VecDeque<String>>>);

impl Mail {
    pub const fn new() -> Mail {
        Mail(Mutex::new(BTreeMap::new()))
    }

    fn boxes(&self) -> MutexGuard<'_, BTreeMap<String, VecDeque<String>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts `service` with nothing waiting: what an earlier game in this process was sent is not for this one.
    /// Before the first time, what comes for it is dropped.
    pub fn open(&self, service: &str) {
        self.boxes().insert(service.into(), VecDeque::new());
    }

    pub fn put(&self, service: &str, message: String) {
        if let Some(waiting) = self.boxes().get_mut(service) {
            waiting.push_back(message);
        }
    }

    /// The oldest message for `service` that was not taken yet.
    pub fn take(&self, service: &str) -> Option<String> {
        self.boxes().get_mut(service)?.pop_front()
    }
}
