//! Simulation state: the horde as structure of arrays, the player, and the state hash.

use crate::scenario::Resolved;
use crate::spawn::spawn_position;
use fixed::{Fx, StateHash, WorldPos};
use rayon::prelude::*;

pub const STATE_ALIVE: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Horde {
    pub chunk_x: Vec<i32>,
    pub chunk_y: Vec<i32>,
    pub local_x: Vec<i32>,
    pub local_y: Vec<i32>,
    pub vel_x: Vec<i32>,
    pub vel_y: Vec<i32>,
    pub health: Vec<i32>,
    pub state: Vec<u32>,
    pub respawn_at: Vec<u32>,
}

impl Horde {
    pub fn pos(&self, i: usize) -> WorldPos {
        WorldPos {
            chunk: [self.chunk_x[i], self.chunk_y[i]],
            local: [Fx(self.local_x[i]), Fx(self.local_y[i])],
        }
    }

    pub fn set_pos(&mut self, i: usize, p: WorldPos) {
        self.chunk_x[i] = p.chunk[0];
        self.chunk_y[i] = p.chunk[1];
        self.local_x[i] = p.local[0].0;
        self.local_y[i] = p.local[1].0;
    }

    pub fn alive(&self, i: usize) -> bool {
        self.state[i] == STATE_ALIVE
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Player {
    pub pos: WorldPos,
    pub damage_taken: u32,
}

#[derive(Clone, Debug)]
pub struct World {
    pub tick: u32,
    pub player: Player,
    pub horde: Horde,
    pub params: Resolved,
}

pub fn spawn_world(r: &Resolved) -> World {
    let n = r.capacity as usize;
    let mut horde = Horde {
        chunk_x: vec![0; n],
        chunk_y: vec![0; n],
        local_x: vec![0; n],
        local_y: vec![0; n],
        vel_x: vec![0; n],
        vel_y: vec![0; n],
        health: vec![r.enemy.health; n],
        state: vec![STATE_ALIVE; n],
        respawn_at: vec![0; n],
    };
    for i in 0..n {
        horde.set_pos(i, spawn_position(r, r.player.start, 0, i as u32));
    }
    World {
        tick: 0,
        player: Player {
            pos: r.player.start,
            damage_taken: 0,
        },
        horde,
        params: r.clone(),
    }
}

impl World {
    pub fn hash(&self) -> StateHash {
        (0..self.horde.health.len()).fold(self.player_hash(), |h, i| h.combine(self.slot_hash(i)))
    }

    fn player_hash(&self) -> StateHash {
        let p = &self.player;
        StateHash::slot(
            u32::MAX,
            &[
                p.pos.chunk[0] as u32,
                p.pos.chunk[1] as u32,
                p.pos.local[0].0 as u32,
                p.pos.local[1].0 as u32,
                p.damage_taken,
            ],
        )
    }

    /// `hash` with the per-slot hashes summed in parallel (wrapping addition, same result).
    pub fn hash_par(&self) -> StateHash {
        let sum = (0..self.horde.health.len())
            .into_par_iter()
            .map(|i| self.slot_hash(i))
            .reduce(StateHash::default, StateHash::combine);
        self.player_hash().combine(sum)
    }

    fn slot_hash(&self, i: usize) -> StateHash {
        let e = &self.horde;
        StateHash::slot(
            i as u32,
            &[
                e.chunk_x[i] as u32,
                e.chunk_y[i] as u32,
                e.local_x[i] as u32,
                e.local_y[i] as u32,
                e.vel_x[i] as u32,
                e.vel_y[i] as u32,
                e.health[i] as u32,
                e.state[i],
                e.respawn_at[i],
            ],
        )
    }
}
