use crate::render::Viewport;
use crate::{Inputs, StateHasher};
use fixed::{Angle, Fx, WorldPos};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerMode3d {
    ViewPlane { viewport: Viewport },
    LockedLook,
}

/// Deterministic yaw/pitch delta tracker combining `MouseInput.pos` turns and right-stick `Inputs::aim`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LookTracker {
    has_sample: bool,
    last_chunk: [i32; 2],
    last_local: [i32; 2],
}

impl LookTracker {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        h.write_u32(u32::from(self.has_sample));
        if self.has_sample {
            for v in self.last_chunk.into_iter().chain(self.last_local) {
                h.write_i32(v);
            }
        }
    }

    /// Returns `[d_yaw, d_pitch]` in signed `Angle` units; `+dx` right produces negative `+Y` yaw.
    pub fn step(
        &mut self,
        inputs: &Inputs,
        slot: usize,
        stick_turn_per_sec: Angle,
        tick_rate: u32,
    ) -> [i64; 2] {
        let (mut dyaw, mut dpitch) = (0i64, 0i64);
        if let Some(m) = inputs.pointer(slot) {
            let pos = m.pos.rebase();
            if self.has_sample {
                let prev = WorldPos {
                    chunk: self.last_chunk,
                    local: [Fx(self.last_local[0]), Fx(self.last_local[1])],
                };
                let delta = prev.delta_to(pos);
                dyaw -= i64::from(delta.x.0) << 16;
                dpitch += i64::from(delta.y.0) << 16;
            }
            self.has_sample = true;
            self.last_chunk = pos.chunk;
            self.last_local = [pos.local[0].0, pos.local[1].0];
        }
        if tick_rate > 0
            && let Some([ax, ay]) = inputs.aim(slot)
        {
            let scale = i128::from(stick_turn_per_sec.bits());
            let den = 32_767i128 * i128::from(tick_rate);
            dyaw -= ((scale * i128::from(ax)) / den) as i64;
            dpitch += ((scale * i128::from(ay)) / den) as i64;
        }
        [dyaw, dpitch]
    }
}
