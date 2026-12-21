/// The longest wait between two tries.
const LONGEST_MS: u64 = 10 * 60_000;

/// When to try something again: after `first_ms`, then twice as long each time, up to ten minutes.
pub(super) struct Retry {
    first_ms: u64,
    wait_ms: u64,
    at_ms: u64,
}

impl Retry {
    pub(super) fn after(first_ms: u64) -> Retry {
        Retry {
            first_ms,
            wait_ms: first_ms,
            at_ms: 0,
        }
    }

    /// The first try was made now.
    pub(super) fn restart(&mut self, now_ms: u64) {
        self.wait_ms = self.first_ms;
        self.at_ms = now_ms + self.wait_ms;
    }

    /// Whether to try again now; if so, the next try is twice as far away.
    pub(super) fn due(&mut self, now_ms: u64) -> bool {
        if now_ms < self.at_ms {
            return false;
        }
        self.wait_ms = (self.wait_ms * 2).min(LONGEST_MS);
        self.at_ms = now_ms + self.wait_ms;
        true
    }
}
