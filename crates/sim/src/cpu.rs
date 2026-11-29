//! The CPU simulator. Later steps add the horde passes between the player move and the hash.

use crate::grid::{Grid, build_grid};
use crate::interact::interact_one;
use crate::player::move_player;
use crate::scenario::Resolved;
use crate::simulator::{Simulator, Snapshot};
use crate::steer::integrate;
use crate::world::{Horde, World, spawn_world};
use fixed::StateHash;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Threads {
    Single,
    Multi,
}

pub struct CpuSim {
    world: World,
    grid: Grid,
    next: Horde,
    #[allow(dead_code)]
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
}

impl Simulator for CpuSim {
    fn tick(&mut self, input: [i8; 2]) -> StateHash {
        move_player(&mut self.world, input);
        build_grid(&self.world, &mut self.grid);
        integrate(&self.world, &self.grid, &mut self.next);
        let mut damage = 0u32;
        for i in 0..self.next.state.len() {
            damage = damage.wrapping_add(interact_one(&self.world, &mut self.next, i));
        }
        self.world.player.damage_taken = self.world.player.damage_taken.wrapping_add(damage);
        std::mem::swap(&mut self.world.horde, &mut self.next);
        self.world.tick = self.world.tick.wrapping_add(1);
        self.world.hash()
    }

    fn tick_index(&self) -> u32 {
        self.world.tick
    }

    fn state_hash(&self) -> StateHash {
        self.world.hash()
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
