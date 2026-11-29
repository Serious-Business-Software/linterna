//! Player movement.

use crate::world::World;
use fixed::{Fx, Vec2Fx};

/// Moves the player by `speed` per axis (scaled by 46341/65536 on a diagonal), clamped to the arena.
pub fn move_player(w: &mut World, input: [i8; 2]) {
    let mut step = w.params.player.speed;
    if input[0] != 0 && input[1] != 0 {
        step = step.mul(Fx(46341));
    }
    let axis = |m: i8| match m.signum() {
        1 => step,
        -1 => step.neg(),
        _ => Fx::ZERO,
    };
    let moved = w
        .player
        .pos
        .offset(Vec2Fx::new(axis(input[0]), axis(input[1])));
    w.player.pos = w.params.clamp_to_arena(moved);
}
