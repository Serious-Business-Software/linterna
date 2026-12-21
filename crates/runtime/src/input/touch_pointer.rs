//! Touches as the pointer (M-31), for games that set `Game::TOUCH` to `TouchMode::Pointer`.
//!
//! The first finger down moves the pointer and holds the left mouse button until it lifts, so a game that reads the
//! mouse plays the same with a finger, and recordings and replays see ordinary mouse input. Other fingers are
//! ignored while it is down. Cancellation and focus loss report `PointerLeft` before the button release so screen-space
//! games can cancel the gesture. A finger that lands and lifts between two frames still presses: its release waits for
//! the next frame, because the button is sampled once a frame.

use super::{ContactId, DeviceEvent, MouseButton, TouchPhase};

/// One finger at a time turned into pointer moves and left button presses.
#[derive(Debug, Default)]
pub struct TouchPointer {
    /// The finger holding the button.
    finger: Option<ContactId>,
    /// Events not yet reported, in order.
    queue: Vec<DeviceEvent>,
}

impl TouchPointer {
    /// Whether a finger holds the button.
    pub fn is_down(&self) -> bool {
        self.finger.is_some()
    }

    /// A finger touched, moved or lifted at `px` window pixels.
    pub fn contact(&mut self, id: ContactId, phase: TouchPhase, px: [f32; 2]) {
        match phase {
            TouchPhase::Start if self.finger.is_none() => {
                self.finger = Some(id);
                self.queue.push(DeviceEvent::Pointer(px));
                self.queue
                    .push(DeviceEvent::MouseButton(MouseButton::Left, true));
            }
            TouchPhase::Move if self.finger == Some(id) => {
                self.queue.push(DeviceEvent::Pointer(px));
            }
            TouchPhase::End if self.finger == Some(id) => {
                self.queue.push(DeviceEvent::Pointer(px));
                self.lift();
            }
            TouchPhase::Cancel if self.finger == Some(id) => self.cancel(),
            _ => {}
        }
    }

    /// Cancels a held finger (the app lost focus or went to the background).
    pub fn release_all(&mut self) {
        if self.finger.is_some() {
            self.cancel();
        }
    }

    fn cancel(&mut self) {
        self.queue.push(DeviceEvent::PointerLeft);
        self.lift();
    }

    fn lift(&mut self) {
        self.finger = None;
        self.queue
            .push(DeviceEvent::MouseButton(MouseButton::Left, false));
    }

    /// Moves this frame's events to `out`. A release that follows a press reported in the same call, and everything
    /// after it, waits for the next call.
    pub fn drain(&mut self, out: &mut Vec<DeviceEvent>) {
        let mut pressed = false;
        let mut split = self.queue.len();
        for (i, event) in self.queue.iter().enumerate() {
            match event {
                DeviceEvent::MouseButton(MouseButton::Left, true) => pressed = true,
                DeviceEvent::MouseButton(MouseButton::Left, false) if pressed => {
                    // The pointer move or cancellation just before the release goes with it.
                    split = if i > 0
                        && matches!(
                            self.queue[i - 1],
                            DeviceEvent::Pointer(_) | DeviceEvent::PointerLeft
                        ) {
                        i - 1
                    } else {
                        i
                    };
                    break;
                }
                _ => {}
            }
        }
        out.extend(self.queue.drain(..split));
    }
}
