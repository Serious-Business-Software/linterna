//! The CPU simulator. Later steps add the horde passes between the player move and the hash.

use crate::grid::{Grid, build_grid_with};
use crate::interact::{interact_one, interact_par};
use crate::player::move_player;
use crate::scenario::Resolved;
use crate::simulator::{Simulator, Snapshot};
use crate::steer::{integrate, integrate_par};
use crate::world::{Horde, World, spawn_world};
use fixed::StateHash;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Threads {
    Single,
    Multi,
}

/// Runs `f` on a dedicated rayon pool of `n` threads, so `Threads::Multi` work inside uses exactly
/// that many.
pub fn with_thread_count(n: usize, f: impl FnOnce() + Send) {
    rayon::ThreadPoolBuilder::new()
        .num_threads(n)
        .build()
        .expect("thread pool")
        .install(f);
}

/// The number of threads `Threads::Multi` work uses here: the installed pool's, or the global pool's.
pub fn current_threads() -> usize {
    rayon::current_num_threads()
}

pub struct CpuSim {
    world: World,
    grid: Grid,
    next: Horde,
    threads: Threads,
}

impl CpuSim {
    pub fn new(r: &Resolved, threads: Threads) -> CpuSim {
        let world = spawn_world(r);
        CpuSim {
            next: world.horde.clone(),
            world,
            grid: Grid::default(),
            threads,
        }
    }

    /// The current world, borrowed. Prefer this to `snapshot()` when only reading, since a snapshot clones everything.
    pub fn world(&self) -> &World {
        &self.world
    }

    /// The horde before the most recent tick, borrowed: the tick's swap leaves it in the write buffer untouched, so
    /// drawing can interpolate from it without a copy. Before the first tick it equals the current horde; after a
    /// `restore` it is stale until the next tick.
    pub fn prev_horde(&self) -> &Horde {
        &self.next
    }
}

impl Simulator for CpuSim {
    fn tick(&mut self, input: [i8; 2]) -> StateHash {
        move_player(&mut self.world, input);
        let par = self.threads == Threads::Multi;
        build_grid_with(&self.world, &mut self.grid, par);
        let damage = if par {
            integrate_par(&self.world, &self.grid, &mut self.next);
            interact_par(&self.world, &mut self.next)
        } else {
            integrate(&self.world, &self.grid, &mut self.next);
            let mut damage = 0u32;
            for i in 0..self.next.state.len() {
                damage = damage.wrapping_add(interact_one(&self.world, &mut self.next, i));
            }
            damage
        };
        self.world.player.damage_taken = self.world.player.damage_taken.wrapping_add(damage);
        std::mem::swap(&mut self.world.horde, &mut self.next);
        self.world.tick = self.world.tick.wrapping_add(1);
        self.state_hash()
    }

    fn tick_index(&self) -> u32 {
        self.world.tick
    }

    fn state_hash(&self) -> StateHash {
        match self.threads {
            Threads::Single => self.world.hash(),
            Threads::Multi => self.world.hash_par(),
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            world: self.world.clone(),
        }
    }

    fn restore(&mut self, s: &Snapshot) {
        self.world = s.world.clone();
        if self.next.state.len() != self.world.horde.state.len() {
            self.next = self.world.horde.clone();
        }
    }
}
