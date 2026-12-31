//! Wind on spring bones (joint limits and springs contract, JSP-44 to JSP-46).

use crate::data::Bone3dId;
use fixed::{Angle, Fx, Vec3Fx};
use serde::{Deserialize, Serialize};

/// The wind of one tick, for [`SpringRig3d::step_in_wind`]. A spring feels as much of it as its [`SpringFeel3d::wind`] says.
///
/// [`SpringRig3d::step_in_wind`]: crate::SpringRig3d::step_in_wind
/// [`SpringFeel3d::wind`]: crate::SpringFeel3d::wind
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wind3d {
    /// Where it blows in the world and how hard, in units per second squared, as gravity is.
    #[serde(with = "game::serde_vec3")]
    pub push: Vec3Fx,
    /// How much of it comes and goes, 0 to 1.
    #[serde(with = "game::serde_fx")]
    pub gust: Fx,
    /// The game's tick, which the gusts go by.
    pub tick: u64,
}

/// A gust is two swings, of 0.4 and 1.1 a second. Tenths of a turn in a second, and how much later each bone is.
const SWINGS: [(u64, u32); 2] = [(4, 1 << 28), (11, 5 << 26)];

impl Wind3d {
    /// The same in every tick.
    pub fn steady(push: Vec3Fx) -> Self {
        Self {
            push,
            ..Self::default()
        }
    }

    /// Lets the share `gust` of it come and go as the ticks do, a little later on each bone than on the one before.
    pub fn gusting(self, gust: Fx, tick: u64) -> Self {
        Self { gust, tick, ..self }
    }

    /// How much of the wind there is at `bone`, from `1 - gust` to 1.
    pub(crate) fn share(&self, bone: Bone3dId, tick_rate: u32) -> Fx {
        let gust = self.gust.clamp(Fx::ZERO, Fx::ONE);
        if gust == Fx::ZERO {
            return Fx::ONE;
        }
        let ticks = 10 * u64::from(tick_rate.clamp(1, 1000));
        let wave = SWINGS.map(|(tenths, later)| {
            // Whole turns fall away, before and after the division.
            let turn = (((self.tick % ticks) * tenths) << 32) / ticks;
            let behind = u32::from(bone.0).wrapping_mul(later);
            Angle((turn as u32).wrapping_sub(behind)).sin()
        });
        let calm = (2 * Fx::ONE.0 - wave[0].0 - wave[1].0) / 4;
        Fx::ONE - gust * Fx(calm)
    }
}
