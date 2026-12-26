//! Buttons and crank, gathered on every refresh and handed to the next tick, so that nothing is lost where a game ticks
//! less often than the display refreshes, and nothing is played twice where it ticks more often.

use crate::device::{Buttons, CrankReading, keys};
use game::crank::Crank;
use game::{Inputs, buttons};

/// What the player did since the last tick.
#[derive(Clone, Debug, Default)]
pub struct Pad {
    held: u8,
    /// Pressed since the last tick, held or not.
    pressed: u8,
    crank: Option<Handle>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Handle {
    angle: u16,
    docked: bool,
    /// Whether `angle` was read while the handle was out, so the next reading is a turn from it.
    known: bool,
    /// Turned since the last tick.
    turned: i32,
}

impl Pad {
    /// Takes in what the device reads now. `crank` is `None` for a game or a device without one.
    pub fn read(&mut self, now: Buttons, crank: Option<CrankReading>) {
        self.held = now.held;
        self.pressed |= now.pressed;
        let Some(now) = crank else {
            self.crank = None;
            return;
        };
        let turn = u32::from(Crank::TURN);
        let angle = (now.angle % turn) as u16;
        let before = self.crank.unwrap_or_default();
        let mut turned = before.turned;
        if before.known && !now.docked {
            // The shorter way round.
            let way = i32::from(angle) - i32::from(before.angle);
            let half = i32::from(Crank::TURN / 2);
            turned += (way + half).rem_euclid(i32::from(Crank::TURN)) - half;
        }
        self.crank = Some(Handle {
            angle: if now.docked && self.crank.is_some() {
                before.angle
            } else {
                angle
            },
            docked: now.docked,
            known: !now.docked,
            turned: if now.docked { 0 } else { turned },
        });
    }

    /// The inputs of the next tick. What was only pressed, and how far the crank turned, is given to one tick.
    pub fn take(&mut self) -> Inputs {
        let now = self.held | core::mem::take(&mut self.pressed);
        let is = |key: u8| now & key != 0;
        let way = |plus: u8, minus: u8| i8::from(is(plus)) - i8::from(is(minus));
        let mut inputs = Inputs::default();
        inputs.players[0].axis = [way(keys::RIGHT, keys::LEFT), way(keys::UP, keys::DOWN)];
        for (key, button) in [
            (keys::A, buttons::ACTION),
            (keys::B, buttons::SECONDARY),
            (keys::MENU, buttons::START),
        ] {
            inputs.players[0].buttons |= if is(key) { button } else { 0 };
        }
        inputs.crank = self.crank.as_mut().map(|handle| {
            // More than fits in one tick waits for the next.
            let change = handle.turned.clamp(-i32::from(i16::MAX), i16::MAX.into());
            handle.turned -= change;
            Crank {
                angle: handle.angle,
                change: change as i16,
                docked: handle.docked,
            }
        });
        inputs
    }

    /// Forgets everything held, and where the crank was: the next reading only says where it is.
    pub fn let_go(&mut self) {
        *self = Pad::default();
    }
}
