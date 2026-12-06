//! Builds the sprite instances for one frame from the last two simulation ticks.

use crate::instance::SpriteInstance;
use crate::present::{Camera, lerp2, relative_units};
use crate::sprites::{SPRITE_FRAMES, SpriteKind};
use fixed::{Fx, WorldPos};
use rayon::prelude::*;
use sim::{Horde, World};

/// Slots handled by one parallel task.
const BLOCK: usize = 4096;

/// `radius * 16` in Q4 scale units, rounded, at least 1 and at most 255.
fn scale_q4(radius: Fx) -> u8 {
    (radius.0 as f32 / 65536.0 * 16.0).round().clamp(1.0, 255.0) as u8
}

fn frame(tick: u32, id: usize) -> u8 {
    ((tick / 8) as usize + id) as u8 % SPRITE_FRAMES as u8
}

/// Clears `out` and fills it with one instance per visible alive enemy in slot order, then the player last. Positions
/// are interpolated from `prev` to `curr` by `t`, except for a slot that was dead in `prev`, which uses `curr` only.
pub fn build_instances(
    prev: &World,
    curr: &World,
    t: f32,
    camera: &Camera,
    out: &mut Vec<SpriteInstance>,
) {
    build_instances_from(&prev.horde, prev.player.pos, curr, t, camera, out);
}

/// `build_instances` with the earlier endpoint given as just its horde and player position, so a caller can pass
/// `CpuSim::prev_horde()` instead of copying a whole world.
pub fn build_instances_from(
    prev_horde: &Horde,
    prev_player: WorldPos,
    curr: &World,
    t: f32,
    camera: &Camera,
    out: &mut Vec<SpriteInstance>,
) {
    out.clear();
    let scale = scale_q4(curr.params.enemy.radius);
    let radius_units = f32::from(scale) / 16.0;
    let slots = curr.horde.state.len();
    let blocks: Vec<Vec<SpriteInstance>> = (0..slots.div_ceil(BLOCK))
        .into_par_iter()
        .map(|b| {
            let mut v = Vec::with_capacity(BLOCK.min(slots - b * BLOCK));
            for i in b * BLOCK..((b + 1) * BLOCK).min(slots) {
                if !curr.horde.alive(i) {
                    continue;
                }
                let now = relative_units(curr.horde.pos(i), camera.center);
                let was_alive = i < prev_horde.state.len() && prev_horde.alive(i);
                let rel = if was_alive {
                    lerp2(relative_units(prev_horde.pos(i), camera.center), now, t)
                } else {
                    now
                };
                if camera.contains(rel, radius_units) {
                    v.push(SpriteInstance::new(
                        rel,
                        SpriteKind::Enemy as u8,
                        frame(curr.tick, i),
                        0,
                        scale,
                    ));
                }
            }
            v
        })
        .collect();
    for block in blocks {
        out.extend(block);
    }
    let rel = lerp2(
        relative_units(prev_player, camera.center),
        relative_units(curr.player.pos, camera.center),
        t,
    );
    let player_scale = scale_q4(curr.params.player.radius);
    out.push(SpriteInstance::new(
        rel,
        SpriteKind::Player as u8,
        frame(curr.tick, 0),
        0,
        player_scale,
    ));
}
