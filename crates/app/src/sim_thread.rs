//! Runs simulation ticks on their own thread so a frame never waits on one, and decides per frame what to run and
//! draw.
//!
//! The simulator moves to the sim thread for a batch of ticks and comes back when they are done. While it is away the
//! renderer presents the instances it built last; while it is home the renderer builds new instances from
//! `CpuSim::prev_horde()` and `CpuSim::world()` without copying either. The ticks and their inputs are exactly those
//! the inline loop would run, so state hashes do not change.

use fixed::{StateHash, WorldPos};
use sim::{CpuSim, Scenario, Simulator};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// What a frame draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Draw {
    /// The simulator is home: build instances from its last two ticks.
    Rebuild,
    /// A batch is running: present the last instances again.
    Repeat,
}

/// One frame's plan: what to draw, then how many ticks to send to the sim thread (0 for none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FramePlan {
    pub draw: Draw,
    pub dispatch: u32,
}

/// The pure scheduling rule. Ticks that come due wait in `pending`, at most `cap` of them, and go out as one batch
/// the next time the simulator is home; ticks beyond the cap are dropped, so game time slows (time dilation) instead of
/// a backlog building up. No plan ever waits for a running batch.
pub struct TickScheduler {
    cap: u32,
    pending: u32,
    dropped: u32,
}

impl TickScheduler {
    pub fn new(cap: u32) -> TickScheduler {
        TickScheduler {
            cap: cap.max(1),
            pending: 0,
            dropped: 0,
        }
    }

    /// Plans one frame: `due` ticks came due on the clock, `paused` discards them, and `home` is whether the simulator
    /// is back from the sim thread.
    pub fn plan(&mut self, due: u32, paused: bool, home: bool) -> FramePlan {
        if !paused {
            let total = self.pending.saturating_add(due);
            self.pending = total.min(self.cap);
            self.dropped = self.dropped.saturating_add(total - self.pending);
        }
        if !home {
            return FramePlan {
                draw: Draw::Repeat,
                dispatch: 0,
            };
        }
        let dispatch = if paused { 0 } else { self.pending };
        self.pending -= dispatch;
        FramePlan {
            draw: Draw::Rebuild,
            dispatch,
        }
    }

    /// Ticks due but not yet sent.
    pub fn pending(&self) -> u32 {
        self.pending
    }

    /// Ticks dropped because the cap was hit while a batch ran.
    pub fn dropped(&self) -> u32 {
        self.dropped
    }
}

/// The inputs for `n` ticks starting at tick `start`: `held` for each when the keys override the script, else the
/// scenario's input at each tick, exactly what running the ticks one by one would feed.
pub fn batch_inputs(
    scenario: &Scenario,
    held: Option<[i8; 2]>,
    start: u32,
    n: u32,
) -> Vec<[i8; 2]> {
    (0..n)
        .map(|i| held.unwrap_or_else(|| scenario.input_at(start.wrapping_add(i))))
        .collect()
}

/// A finished batch: the simulator back, the player position before its last tick, and each tick's hash and time.
pub struct Done {
    pub sim: CpuSim,
    pub prev_player: WorldPos,
    pub ticks: Vec<(StateHash, Duration)>,
}

/// The sim thread. Dropping it ends the thread after any running batch.
pub struct SimThread {
    tx: Option<Sender<(CpuSim, Vec<[i8; 2]>)>>,
    rx: Receiver<Done>,
    handle: Option<JoinHandle<()>>,
}

impl SimThread {
    pub fn spawn() -> SimThread {
        let (tx, work) = channel::<(CpuSim, Vec<[i8; 2]>)>();
        let (done, rx) = channel();
        let handle = std::thread::Builder::new()
            .name("sim".into())
            .spawn(move || {
                for (mut sim, inputs) in work {
                    let mut prev_player = sim.world().player.pos;
                    let ticks = inputs
                        .into_iter()
                        .map(|input| {
                            prev_player = sim.world().player.pos;
                            let start = Instant::now();
                            let hash = sim.tick(input);
                            (hash, start.elapsed())
                        })
                        .collect();
                    let batch = Done {
                        sim,
                        prev_player,
                        ticks,
                    };
                    if done.send(batch).is_err() {
                        break;
                    }
                }
            })
            .expect("spawning the sim thread");
        SimThread {
            tx: Some(tx),
            rx,
            handle: Some(handle),
        }
    }

    /// Sends `sim` to run one tick per input, in order.
    pub fn dispatch(&self, sim: CpuSim, inputs: Vec<[i8; 2]>) {
        if let Some(tx) = &self.tx {
            // A send fails only if the thread panicked; `try_collect` reports that.
            let _ = tx.send((sim, inputs));
        }
    }

    /// The finished batch, if there is one. Panics if the sim thread panicked, so a tick panic is not swallowed.
    pub fn try_collect(&self) -> Option<Done> {
        match self.rx.try_recv() {
            Ok(d) => Some(d),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => panic!("the sim thread stopped"),
        }
    }
}

impl Drop for SimThread {
    fn drop(&mut self) {
        self.tx = None;
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
