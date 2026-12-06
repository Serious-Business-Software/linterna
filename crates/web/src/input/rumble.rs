//! Best-effort rumble output for browser pads.

use runtime::input::{PadId, Rumble, RumbleError};

use super::PadSnapshots;

/// The single-intensity pulse a browser actuator can play.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HapticPulse {
    pub intensity: f64,
    pub duration_ms: f64,
}

/// The pulse for an effect, or `None` when a zero duration asks for a stop. The stronger motor
/// sets the one intensity the browser exposes, scaled from the engine's `u16` range.
pub fn haptic_pulse(effect: Rumble) -> Option<HapticPulse> {
    (effect.duration_ms != 0).then(|| HapticPulse {
        intensity: f64::from(effect.low.max(effect.high)) / f64::from(u16::MAX),
        duration_ms: f64::from(effect.duration_ms),
    })
}

/// Output goes only to a pad the last poll still reports.
pub fn haptic_target(pads: &PadSnapshots, pad: PadId) -> Result<(), RumbleError> {
    if pads.is_connected(pad) {
        Ok(())
    } else {
        Err(RumbleError::Disconnected)
    }
}
