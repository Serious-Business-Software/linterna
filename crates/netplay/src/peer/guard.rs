//! Hostile-traffic flood tracker and fixed per-peer sending budget (rules 17, 36, 36a).

use crate::PeerId;
use crate::peer::{
    HOSTILE_LIMIT, HOSTILE_WINDOW_MS, MAX_DATAGRAMS_PER_SEC, MAX_INPUT_DATAGRAMS_PER_SEC,
};
use std::collections::{BTreeMap, VecDeque};

/// Minimum spacing between consecutive `Inputs` datagrams so high-refresh hosts (120/240 Hz)
/// pace smoothly at ~60/s without exhausting the 1 s window in <500 ms (rule 17).
const MIN_INPUT_SEND_INTERVAL_MS: u64 = 1000 / (MAX_INPUT_DATAGRAMS_PER_SEC as u64);

/// Sliding-window counter of dropped-and-counted hostile datagrams per peer (rule 36).
///
/// Each peer's window holds at most `HOSTILE_LIMIT + 1` timestamps so a flood cannot grow memory.
#[derive(Default)]
pub(crate) struct HostileTracker {
    windows: BTreeMap<PeerId, VecDeque<u64>>,
}

impl HostileTracker {
    /// Records one hostile datagram from `peer` at `now_ms`.
    /// Returns `true` when `peer` exceeds [`HOSTILE_LIMIT`] (100) hostile datagrams within [`HOSTILE_WINDOW_MS`] (10 s).
    pub(crate) fn record(&mut self, peer: PeerId, now_ms: u64) -> bool {
        let win = self.windows.entry(peer).or_default();
        prune_window(win, now_ms, HOSTILE_WINDOW_MS);
        if win.len() <= HOSTILE_LIMIT {
            win.push_back(now_ms);
        } else {
            win.pop_front();
            win.push_back(now_ms);
        }
        win.len() > HOSTILE_LIMIT
    }
}

/// Fixed per-peer sliding-1-second sending budget in rule 17 priority order.
///
/// Caps total outgoing datagrams at [`MAX_DATAGRAMS_PER_SEC`] (200/s, group sends counted once,
/// including `Ping`, `Pong`, and `ConfirmedAck`), `Inputs` at [`MAX_INPUT_DATAGRAMS_PER_SEC`] (60/s),
/// and the spectator stream at [`MAX_SPECTATOR_DATAGRAMS_PER_SEC`] (40/s).
#[derive(Default)]
pub(crate) struct SendBudget {
    total: VecDeque<u64>,
    inputs: VecDeque<u64>,
}

impl SendBudget {
    pub(crate) fn prune(&mut self, now_ms: u64) {
        prune_window(&mut self.total, now_ms, 1000);
        prune_window(&mut self.inputs, now_ms, 1000);
    }

    pub(crate) fn can_send_inputs(&mut self, now_ms: u64) -> bool {
        self.prune(now_ms);
        if self.total.len() >= MAX_DATAGRAMS_PER_SEC
            || self.inputs.len() >= MAX_INPUT_DATAGRAMS_PER_SEC
        {
            return false;
        }
        self.inputs
            .back()
            .is_none_or(|&last| now_ms.saturating_sub(last) >= MIN_INPUT_SEND_INTERVAL_MS)
    }

    pub(crate) fn note_inputs(&mut self, now_ms: u64) {
        self.total.push_back(now_ms);
        self.inputs.push_back(now_ms);
    }

    pub(crate) fn try_take_total(&mut self, now_ms: u64) -> bool {
        self.prune(now_ms);
        if self.total.len() >= MAX_DATAGRAMS_PER_SEC {
            return false;
        }
        self.total.push_back(now_ms);
        true
    }

    pub(crate) fn remaining_total(&mut self, now_ms: u64) -> usize {
        self.prune(now_ms);
        MAX_DATAGRAMS_PER_SEC.saturating_sub(self.total.len())
    }
}

fn prune_window(win: &mut VecDeque<u64>, now_ms: u64, window_ms: u64) {
    while win
        .front()
        .is_some_and(|&t| now_ms.saturating_sub(t) >= window_ms)
    {
        win.pop_front();
    }
}
