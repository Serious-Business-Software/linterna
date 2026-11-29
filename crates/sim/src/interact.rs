//! Contact damage, the aura, death and respawn for one slot, on the post-integration state.

use crate::spawn::spawn_position;
use crate::world::{Horde, STATE_ALIVE, World};
use fixed::ops;

/// Applies this tick's interaction to slot `i` in `next` and returns the contact damage it deals
/// to the player (0 or `contact_damage`). `w` supplies the tick, the player and the parameters.
pub fn interact_one(w: &World, next: &mut Horde, i: usize) -> u32 {
    let (e, p) = (&w.params.enemy, &w.params.player);
    if next.alive(i) {
        let dist_sq = next.pos(i).delta_to(w.player.pos).length_sq_raw();
        let touch = u64::from((e.radius.0.wrapping_add(p.radius.0)) as u32);
        let aura = u64::from(p.aura_radius.0 as u32);
        let damage = if dist_sq < touch * touch {
            p.contact_damage as u32
        } else {
            0
        };
        if dist_sq < aura * aura {
            next.health[i] = ops::sub(next.health[i], p.aura_damage);
            if next.health[i] <= 0 {
                next.state[i] = 0;
                next.respawn_at[i] = w.tick.wrapping_add(e.respawn_delay);
                next.vel_x[i] = 0;
                next.vel_y[i] = 0;
            }
        }
        damage
    } else {
        if w.tick >= next.respawn_at[i] {
            next.set_pos(i, spawn_position(&w.params, w.player.pos, w.tick, i as u32));
            next.health[i] = e.health;
            next.vel_x[i] = 0;
            next.vel_y[i] = 0;
            next.state[i] = STATE_ALIVE;
        }
        0
    }
}
