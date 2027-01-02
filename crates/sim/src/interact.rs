//! Contact damage, the aura, death and respawn for one slot, on the post-integration state.

use crate::spawn::spawn_position;
use crate::world::{Horde, STATE_ALIVE, World};
use fixed::{Fx, WorldPos, ops};
use rayon::prelude::*;

/// One slot's mutable fields by value, so a parallel pass can own exactly one slot.
#[derive(Clone, Copy)]
pub struct Slot {
    pub pos: WorldPos,
    pub vel: [i32; 2],
    pub health: i32,
    pub state: u32,
    pub respawn_at: u32,
}

impl Slot {
    pub fn load(h: &Horde, i: usize) -> Slot {
        Slot {
            pos: h.pos(i),
            vel: [h.vel_x[i], h.vel_y[i]],
            health: h.health[i],
            state: h.state[i],
            respawn_at: h.respawn_at[i],
        }
    }
}

/// Applies this tick's interaction to slot `i` in `next` and returns the contact damage it deals
/// to the player (0 or `contact_damage`). `w` supplies the tick, the player and the parameters.
pub fn interact_one(w: &World, next: &mut Horde, i: usize) -> u32 {
    let mut s = Slot::load(next, i);
    let (damage, changed) = interaction(w, i, &mut s);
    if !changed {
        return damage;
    }
    next.set_pos(i, s.pos);
    next.vel_x[i] = s.vel[0];
    next.vel_y[i] = s.vel[1];
    next.health[i] = s.health;
    next.state[i] = s.state;
    next.respawn_at[i] = s.respawn_at;
    damage
}

/// The per-slot rule behind `interact_one`, on a slot value.
pub fn interact_slot(w: &World, i: usize, s: &mut Slot) -> u32 {
    interaction(w, i, s).0
}

// Player damage is independent of a slot mutation. Avoid writing all nine
// arrays for distant agents, contact-only damage and pending respawns.
fn interaction(w: &World, i: usize, s: &mut Slot) -> (u32, bool) {
    let (e, p) = (&w.params.enemy, &w.params.player);
    if s.state == STATE_ALIVE {
        let dist_sq = s.pos.delta_to(w.player.pos).length_sq_raw();
        let touch = u64::from((e.radius.0.wrapping_add(p.radius.0)) as u32);
        let aura = u64::from(p.aura_radius.0 as u32);
        let damage = if dist_sq < touch * touch {
            p.contact_damage as u32
        } else {
            0
        };
        let in_aura = dist_sq < aura * aura;
        if in_aura {
            s.health = ops::sub(s.health, p.aura_damage);
            if s.health <= 0 {
                s.state = 0;
                s.respawn_at = w.tick.wrapping_add(e.respawn_delay);
                s.vel = [0, 0];
            }
        }
        (damage, in_aura)
    } else {
        let respawn = w.tick >= s.respawn_at;
        if respawn {
            s.pos = spawn_position(&w.params, w.player.pos, w.tick, i as u32);
            s.health = e.health;
            s.vel = [0, 0];
            s.state = STATE_ALIVE;
        }
        (0, respawn)
    }
}

/// Runs `interact_slot` over every slot in parallel (each task owns one slot) and returns the
/// total damage, summed with wrapping addition so the order does not matter.
pub fn interact_par(w: &World, next: &mut Horde) -> u32 {
    next.chunk_x
        .par_iter_mut()
        .zip(next.chunk_y.par_iter_mut())
        .zip(next.local_x.par_iter_mut())
        .zip(next.local_y.par_iter_mut())
        .zip(next.vel_x.par_iter_mut())
        .zip(next.vel_y.par_iter_mut())
        .zip(next.health.par_iter_mut())
        .zip(next.state.par_iter_mut())
        .zip(next.respawn_at.par_iter_mut())
        .enumerate()
        .map(|(i, f)| {
            let ((((((((cx, cy), lx), ly), vx), vy), hp), st), ra) = f;
            let mut s = Slot {
                pos: WorldPos {
                    chunk: [*cx, *cy],
                    local: [Fx(*lx), Fx(*ly)],
                },
                vel: [*vx, *vy],
                health: *hp,
                state: *st,
                respawn_at: *ra,
            };
            let (damage, changed) = interaction(w, i, &mut s);
            if !changed {
                return damage;
            }
            (*cx, *cy) = (s.pos.chunk[0], s.pos.chunk[1]);
            (*lx, *ly) = (s.pos.local[0].0, s.pos.local[1].0);
            (*vx, *vy) = (s.vel[0], s.vel[1]);
            (*hp, *st, *ra) = (s.health, s.state, s.respawn_at);
            damage
        })
        .reduce(|| 0, u32::wrapping_add)
}
