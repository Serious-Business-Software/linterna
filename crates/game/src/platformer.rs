//! Platformer jump feel: coyote time, jump buffering, variable jump height, an optional hang at the top of a jump
//! and a heavier fall, as plain state a game keeps next to its player.
//!
//! [`Jump`] knows nothing about collision. Each tick the game says whether the player stood on the ground after
//! last tick's move, whether jump is held and the current vertical speed (positive is up), and gets back the new
//! vertical speed with gravity applied and whether a jump started. The game then moves and collides as usual.
//!
//! ```
//! use game::platformer::{Jump, JumpConfig};
//! use fixed::Fx;
//!
//! let config = JumpConfig::default();
//! let mut jump = Jump::default();
//! let (mut y, mut vy, mut on_ground) = (Fx::ZERO, Fx::ZERO, true);
//! for tick in 0..60 {
//!     let step = jump.step(&config, on_ground, tick < 10, vy);
//!     vy = step.vy;
//!     y += vy;
//!     on_ground = y <= Fx::ZERO;
//!     if on_ground {
//!         (y, vy) = (Fx::ZERO, Fx::ZERO);
//!     }
//! }
//! ```

use fixed::Fx;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{HashState, StateHasher};

/// A count that has run out: no ground to jump from, or no press waiting.
const NEVER: u32 = u32::MAX;

/// How a jump feels. Speeds are world units per tick and gravities world units per tick per tick, all positive.
///
/// Fixed-point fields save as raw Q16.16 integers (`65536` is one), like [`crate::serde_fx`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct JumpConfig {
    /// Ticks after the last tick on the ground in which a jump press still jumps. 0 means only on the ground.
    pub coyote_ticks: u32,
    /// Ticks a jump press waits for the ground: a press on tick `p` jumps on the first tick up to `p + buffer_ticks`
    /// that allows a jump. 0 means only the tick it is pressed.
    pub buffer_ticks: u32,
    /// The upward speed a jump starts with.
    #[serde(with = "crate::serde_fx")]
    #[schemars(with = "i32")]
    pub jump_speed: Fx,
    /// Gravity while moving up.
    #[serde(with = "crate::serde_fx")]
    #[schemars(with = "i32")]
    pub rise_gravity: Fx,
    /// Gravity while still or moving down; more than `rise_gravity` lands with weight.
    #[serde(with = "crate::serde_fx")]
    #[schemars(with = "i32")]
    pub fall_gravity: Fx,
    /// The fastest the player falls.
    #[serde(with = "crate::serde_fx")]
    #[schemars(with = "i32")]
    pub max_fall: Fx,
    /// Letting go of jump while a jump still rises faster than this cuts the upward speed to it, once per jump.
    /// Set it to `jump_speed` or more to turn variable height off.
    #[serde(with = "crate::serde_fx")]
    #[schemars(with = "i32")]
    pub cut_speed: Fx,
    /// While jump is held in the air and the vertical speed is within this of zero, gravity is `apex_gravity`
    /// instead, so the jump hangs at its top. 0 turns the hang off.
    #[serde(with = "crate::serde_fx")]
    #[schemars(with = "i32")]
    pub apex_speed: Fx,
    /// Gravity during the hang at the top of a jump.
    #[serde(with = "crate::serde_fx")]
    #[schemars(with = "i32")]
    pub apex_gravity: Fx,
}

impl Default for JumpConfig {
    /// Wickwood's jump in tiles per tick at 60 ticks a second: about three tiles high, 6 ticks of coyote time,
    /// 7 of buffering, and no apex hang.
    fn default() -> Self {
        Self {
            coyote_ticks: 6,
            buffer_ticks: 7,
            jump_speed: Fx::ratio(360, 1000),
            rise_gravity: Fx::ratio(18, 1000),
            fall_gravity: Fx::ratio(26, 1000),
            max_fall: Fx::ratio(420, 1000),
            cut_speed: Fx::ratio(140, 1000),
            apex_speed: Fx::ZERO,
            apex_gravity: Fx::ratio(9, 1000),
        }
    }
}

/// What one [`Jump::step`] gives back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JumpStep {
    /// The vertical speed to move by this tick, positive up, with the jump, any cut and gravity applied.
    pub vy: Fx,
    /// A jump started this tick (for a sound or dust).
    pub jumped: bool,
}

/// One player's jump state. It lives in the game state, saves with serde and hashes with [`HashState`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Jump {
    /// Ticks since the player last stood on the ground (0 on the ground); `u32::MAX` once a jump has used it up.
    air_ticks: u32,
    /// Ticks since jump was last pressed, or `u32::MAX` when no press is waiting.
    press_age: u32,
    /// Jump was held last tick, to tell a new press from a hold.
    held: bool,
    /// A jump is rising and can still be cut by letting go.
    rising: bool,
}

impl Default for Jump {
    /// In the air with nothing pressed.
    fn default() -> Self {
        Self {
            air_ticks: NEVER,
            press_age: NEVER,
            held: false,
            rising: false,
        }
    }
}

impl Jump {
    /// One tick. `on_ground` is whether the player stood on the ground after last tick's move, `held` whether
    /// jump is held this tick and `vy` the vertical speed now (positive up).
    pub fn step(&mut self, config: &JumpConfig, on_ground: bool, held: bool, vy: Fx) -> JumpStep {
        let pressed = held && !self.held;
        self.held = held;
        self.air_ticks = if on_ground {
            0
        } else {
            self.air_ticks.saturating_add(1)
        };
        self.press_age = if pressed {
            0
        } else {
            self.press_age.saturating_add(1)
        };

        let mut vy = vy;
        let jumped = self.can_jump(config) && self.buffered(config);
        if jumped {
            vy = config.jump_speed;
            self.air_ticks = NEVER;
            self.press_age = NEVER;
            self.rising = true;
        }
        if self.rising && !held && vy > config.cut_speed {
            vy = config.cut_speed;
            self.rising = false;
        }
        if vy <= Fx::ZERO {
            self.rising = false;
        }
        let gravity = if held && !on_ground && vy.abs() < config.apex_speed {
            config.apex_gravity
        } else if vy > Fx::ZERO {
            config.rise_gravity
        } else {
            config.fall_gravity
        };
        JumpStep {
            vy: (vy - gravity).max(-config.max_fall),
            jumped,
        }
    }

    /// Whether a press now would jump: on the ground or within coyote time, and that time not used by a jump.
    pub fn can_jump(&self, config: &JumpConfig) -> bool {
        self.air_ticks <= config.coyote_ticks
    }

    /// Whether a jump press is waiting for the ground.
    pub fn buffered(&self, config: &JumpConfig) -> bool {
        self.press_age <= config.buffer_ticks
    }

    /// Whether a jump is rising and letting go would still cut it.
    pub fn rising(&self) -> bool {
        self.rising
    }
}

impl HashState for Jump {
    fn hash(&self, h: &mut StateHasher) {
        h.write(&self.air_ticks);
        h.write(&self.press_age);
        h.write(&self.held);
        h.write(&self.rising);
    }
}
