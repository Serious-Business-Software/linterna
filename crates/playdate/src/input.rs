//! Playdate hardware button, crank, and accelerometer mapping into Linterna's [`game::Inputs`].

use game::input::{MouseInput, buttons, canonical_aim};
use game::{Inputs, Motion};

pub const BTN_LEFT: u32 = 1 << 0;
pub const BTN_RIGHT: u32 = 1 << 1;
pub const BTN_UP: u32 = 1 << 2;
pub const BTN_DOWN: u32 = 1 << 3;
pub const BTN_B: u32 = 1 << 4;
pub const BTN_A: u32 = 1 << 5;

const CRANK_DEADZONE_DEG: f32 = 1.5;
const CRANK_DEG_PER_NOTCH: f32 = 15.0;
const ACCEL_UNITS_PER_G: f32 = 64.0;

/// How the Playdate crank maps onto Linterna's deterministic input surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CrankMode {
    #[default]
    Vertical,
    Horizontal,
    Aim,
    Wheel,
    Off,
}

/// Raw per-frame hardware state read from the Playdate C API.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlaydateRawInput {
    pub buttons: u32,
    pub crank_deg: f32,
    pub crank_delta_deg: f32,
    pub crank_docked: bool,
    pub accel: Option<[f32; 3]>,
}

/// Maps raw Playdate hardware inputs into one deterministic Linterna [`Inputs`] tick.
pub fn map_inputs(raw: &PlaydateRawInput, crank_mode: CrankMode, wants_motion: bool) -> Inputs {
    let mut inputs = Inputs::default();
    let mut ax = i8::from((raw.buttons & BTN_RIGHT) != 0) - i8::from((raw.buttons & BTN_LEFT) != 0);
    let mut ay = i8::from((raw.buttons & BTN_UP) != 0) - i8::from((raw.buttons & BTN_DOWN) != 0);
    let mut btns = 0u16;
    if (raw.buttons & BTN_A) != 0 {
        btns |= buttons::ACTION;
    }
    if (raw.buttons & BTN_B) != 0 {
        btns |= buttons::BACK | buttons::SECONDARY;
    }

    if !raw.crank_docked {
        match crank_mode {
            CrankMode::Vertical => {
                if let Some(dir) = crank_direction(raw.crank_delta_deg) {
                    ay = (ay + dir).clamp(-1, 1);
                }
            }
            CrankMode::Horizontal => {
                if let Some(dir) = crank_direction(raw.crank_delta_deg) {
                    ax = (ax + dir).clamp(-1, 1);
                }
            }
            CrankMode::Aim if raw.crank_deg.is_finite() => {
                let rad = raw.crank_deg.to_radians();
                let scale = f32::from(i16::MAX);
                let x = (rad.cos() * scale).round().clamp(-scale, scale) as i16;
                let y = (rad.sin() * scale).round().clamp(-scale, scale) as i16;
                inputs.aim[0] = canonical_aim(Some([x, y]));
            }
            CrankMode::Wheel if raw.crank_delta_deg.is_finite() => {
                let notches = (raw.crank_delta_deg / CRANK_DEG_PER_NOTCH)
                    .round()
                    .clamp(f32::from(i16::MIN), f32::from(i16::MAX))
                    as i16;
                if notches != 0 {
                    inputs.mouse = Some(MouseInput {
                        wheel: notches,
                        ..MouseInput::default()
                    });
                }
            }
            CrankMode::Aim | CrankMode::Wheel | CrankMode::Off => {}
        }
    }

    inputs.players[0].axis = [ax, ay];
    inputs.players[0].buttons = btns;

    if wants_motion
        && let Some(accel) = raw.accel
        && accel.iter().all(|v| v.is_finite())
    {
        let down = accel.map(|g| {
            (g * ACCEL_UNITS_PER_G)
                .round()
                .clamp(f32::from(i8::MIN), f32::from(i8::MAX)) as i8
        });
        inputs.motion = Some(Motion {
            down,
            ..Motion::default()
        });
    }
    inputs
}

fn crank_direction(delta_deg: f32) -> Option<i8> {
    if delta_deg.is_finite() && delta_deg.abs() > CRANK_DEADZONE_DEG {
        Some(if delta_deg > 0.0 { 1 } else { -1 })
    } else {
        None
    }
}
