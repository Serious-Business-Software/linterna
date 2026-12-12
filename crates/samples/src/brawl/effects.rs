//! The effect switches Knockabout keeps on keys 1 to 7 (0 for all), and the hit-flash material. Hit stop and slow
//! motion are round [`Rules`]; the rest only change what is drawn.

use super::rules::Rules;
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

/// The hit-flash material: `shaders/hit_flash.wgsl`, whitening a shape by its first custom value. Its id stays
/// `juice_flash`, the name draw lists, captures and saved render state already use.
pub const FLASH: MaterialId = MaterialId::new("juice_flash");
/// Every shader the game registers, embedded so a released game needs no files.
pub const SHADERS: &[ShaderSource] = &[ShaderSource::material(
    "juice_flash",
    include_str!("../../shaders/hit_flash.wgsl"),
)];

/// The switchable effects; also the config, so a run can start with some on (`--set /crt=true`).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(default)]
pub struct Effects {
    pub hit_stop: bool,
    pub shake: bool,
    pub flash: bool,
    pub slow_motion: bool,
    pub particles: bool,
    pub crt: bool,
    pub bloom: bool,
}

/// Each effect's name, in key order: key 1 switches the first.
pub const EFFECT_NAMES: [&str; 7] = [
    "Hit stop",
    "Screen shake",
    "Hit flash",
    "Slow motion",
    "Particles",
    "CRT",
    "Bloom",
];

/// The buttons that switch the effects, in key order: player two's seven buttons, which the bindings put on keys
/// 1 to 7. Player three's action button (key 0) switches them all.
pub const SWITCHES: [u16; 7] = [
    buttons::ACTION,
    buttons::SECONDARY,
    buttons::START,
    buttons::BACK,
    buttons::RUN,
    buttons::INTERACT,
    buttons::SLEEP,
];

impl Effects {
    /// Every effect on.
    pub const ALL: Effects = Effects {
        hit_stop: true,
        shake: true,
        flash: true,
        slow_motion: true,
        particles: true,
        crt: true,
        bloom: true,
    };

    fn slot(&mut self, n: usize) -> &mut bool {
        match n {
            0 => &mut self.hit_stop,
            1 => &mut self.shake,
            2 => &mut self.flash,
            3 => &mut self.slow_motion,
            4 => &mut self.particles,
            5 => &mut self.crt,
            _ => &mut self.bloom,
        }
    }

    /// Whether the `n`th effect, in key order, is on.
    pub fn get(mut self, n: usize) -> bool {
        *self.slot(n)
    }

    /// Switches the `n`th effect, in key order.
    pub fn toggle(&mut self, n: usize) {
        let on = self.slot(n);
        *on = !*on;
    }

    /// Whether the `n`th effect is a round rule, taking effect at the next round.
    pub fn is_rule(n: usize) -> bool {
        n == 0 || n == 3
    }

    /// The rules a round started now plays with.
    pub fn rules(self) -> Rules {
        Rules {
            hit_stop: self.hit_stop,
            slow_motion: self.slow_motion,
        }
    }
}
