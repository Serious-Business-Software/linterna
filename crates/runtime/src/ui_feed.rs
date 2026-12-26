//! What the UI host reads from the runners' host event stream (UI contract, Fixed rule 10): the mouse in Q16
//! virtual screen pixels through the letterbox (input contract rule 4), touch contacts, and text for the field
//! being edited. Both runners feed it the same `HostEvent`s they give `LiveInput`, so the desktop window and the
//! web player resolve the same device trace to the same recorded actions. Presentation only: nothing here is
//! recorded except through `ui::Host::resolve`.

use crate::input::{DeviceEvent, HostEvent, KeyCode, MouseButton, TextEvent, TouchPhase};
use fixed::{Fx, Vec2Fx};
use game::mouse_buttons;

/// A trackpad's pixels per wheel notch, as the game's own mouse input counts them.
const WHEEL_PIXELS_PER_NOTCH: f32 = 16.0;

/// The pointer, touches and text the UI has seen since the last due tick.
#[derive(Clone, Debug, Default)]
pub struct UiFeed {
    viewport: [u32; 2],
    screen: game::ScreenSetup,
    cursor: Option<[f32; 2]>,
    buttons: u8,
    wheel: f32,
    touches: Vec<ui::UiTouch>,
    text: Vec<ui::TextEvent>,
    blurred: bool,
}

/// One due tick's worth of UI input.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UiTick {
    pub pointer: ui::UiPointer,
    pub touches: Vec<ui::UiTouch>,
    pub text: Vec<ui::TextEvent>,
}

impl UiFeed {
    pub fn new(viewport: [u32; 2]) -> UiFeed {
        UiFeed {
            viewport,
            ..UiFeed::default()
        }
    }

    /// Maps pointers and touches through `setup`'s frame onto its screen from now on (E5 rule 7).
    pub fn set_screen(&mut self, setup: game::ScreenSetup) {
        self.screen = setup;
    }

    /// The drawable's size in pixels, which the letterbox is cut from.
    pub fn set_viewport(&mut self, viewport: [u32; 2]) {
        self.viewport = viewport;
    }

    /// How much of each side of the screen the device covers, for the widgets placed in the safe area.
    pub fn safe_area(&self) -> ui::Insets {
        self.screen.place(self.viewport).safe.into()
    }

    /// Reads one frame's host events in order. While `editing`, Backspace, Enter and Escape go to the field as
    /// erase, submit and cancel.
    pub fn ingest(&mut self, events: &[HostEvent], editing: bool) {
        for event in events {
            match event {
                HostEvent::Viewport(size) => self.viewport = *size,
                HostEvent::Text(TextEvent::Preedit(s)) => {
                    self.text.push(ui::TextEvent::Preedit(s.clone()))
                }
                HostEvent::Text(TextEvent::Commit(s)) => {
                    self.text.push(ui::TextEvent::Commit(s.clone()))
                }
                HostEvent::Device(device) => self.device(device, editing),
                HostEvent::Capture(_) => {}
            }
        }
    }

    fn device(&mut self, event: &DeviceEvent, editing: bool) {
        match *event {
            DeviceEvent::Pointer(px) if px.iter().all(|v| v.is_finite()) => self.cursor = Some(px),
            DeviceEvent::PointerLeft => {
                self.cursor = None;
                self.buttons = 0;
            }
            DeviceEvent::MouseButton(button, down) => {
                let bit = match button {
                    MouseButton::Left => mouse_buttons::LEFT,
                    MouseButton::Right => mouse_buttons::RIGHT,
                    MouseButton::Middle => mouse_buttons::MIDDLE,
                };
                self.buttons = if down {
                    self.buttons | bit
                } else {
                    self.buttons & !bit
                };
            }
            DeviceEvent::WheelLines(lines) if lines.is_finite() => self.wheel += lines,
            DeviceEvent::WheelPixels(px) if px.is_finite() => {
                self.wheel += px / WHEEL_PIXELS_PER_NOTCH
            }
            DeviceEvent::Touch { id, phase, px } => {
                let phase = match phase {
                    TouchPhase::Start => ui::TouchPhase::Start,
                    TouchPhase::Move => ui::TouchPhase::Move,
                    TouchPhase::End => ui::TouchPhase::End,
                    TouchPhase::Cancel => ui::TouchPhase::Cancel,
                };
                if let Some(pos) = self.project(px) {
                    self.touches.push(ui::UiTouch { id, phase, pos });
                }
            }
            DeviceEvent::Key(key, true) if editing => match key {
                KeyCode::Backspace => self.text.push(ui::TextEvent::Erase),
                KeyCode::Enter | KeyCode::NumpadEnter => self.text.push(ui::TextEvent::Submit),
                KeyCode::Escape => self.text.push(ui::TextEvent::Cancel),
                _ => {}
            },
            DeviceEvent::Focus(false) => {
                // The window is where it was, and its place is told only when it changes.
                *self = UiFeed {
                    screen: self.screen,
                    blurred: true,
                    ..UiFeed::new(self.viewport)
                };
            }
            _ => {}
        }
    }

    /// Whether the window lost focus since the last call, so the host should blur.
    pub fn take_blur(&mut self) -> bool {
        std::mem::take(&mut self.blurred)
    }

    /// Releases held pointer buttons, wheel travel, pending touches, and queued text without
    /// discarding cursor position.
    pub fn clear_pointer(&mut self) {
        self.buttons = 0;
        self.wheel = 0.0;
        self.touches.clear();
        self.text.clear();
    }

    /// The input for the next due tick: the mouse as it is now, with the whole wheel notches turned since the last
    /// tick, and the touches and text in arrival order, each given to one tick only.
    pub fn take_tick(&mut self) -> UiTick {
        let notches = self.wheel.trunc();
        self.wheel -= notches;
        UiTick {
            pointer: ui::UiPointer {
                pos: self.cursor.and_then(|px| self.project(px)),
                buttons: self.buttons,
                wheel: notches.clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16,
            },
            touches: std::mem::take(&mut self.touches),
            text: std::mem::take(&mut self.text),
        }
    }

    /// A drawable pixel in whole virtual screen pixels, as `Inputs::fingers` has them.
    pub(crate) fn screen_units(&self, px: [f32; 2]) -> [i16; 2] {
        let pos = self.project(px).unwrap_or_default();
        [pos.x, pos.y].map(|v| {
            let units = v.raw() >> 16;
            units.clamp(i16::MIN.into(), i16::MAX.into()) as i16
        })
    }

    /// An area of the virtual screen as `[left, top, right, bottom]` drawable pixels.
    pub(crate) fn on_drawable(&self, area: ui::UiRect) -> [f32; 4] {
        let [left, top, width, height] = self.screen.place(self.viewport).rect.map(|n| n as f32);
        let [fw, fh] = self.screen.screen.size.map(f32::from);
        let [x, y, w, h] = [area.x, area.y, area.w, area.h].map(|v| v.raw() as f32 / 65536.);
        [
            left + x * width / fw,
            top + y * height / fh,
            left + (x + w) * width / fw,
            top + (y + h) * height / fh,
        ]
    }

    /// A drawable pixel in Q16 virtual screen pixels through the letterbox, floored to a raw unit; a pixel in the
    /// bars lands outside the virtual screen.
    pub(crate) fn project(&self, px: [f32; 2]) -> Option<Vec2Fx> {
        let [left, top, width, height] = self.screen.place(self.viewport).rect;
        let [fw, fh] = self.screen.screen.size.map(i32::from);
        if width == 0 || height == 0 || !px.iter().all(|v| v.is_finite()) {
            return None;
        }
        let axis = |pixel: f32, start: u32, extent: u32, size: i32| {
            let raw = (f64::from(pixel) * 65536.0).floor() as i64 - i64::from(start) * 65536;
            let scaled = i128::from(raw) * i128::from(size) * 65536 / (i128::from(extent) * 65536);
            Fx(scaled.clamp(i128::from(i32::MIN), i128::from(i32::MAX)) as i32)
        };
        Some(Vec2Fx::new(
            axis(px[0], left, width, fw),
            axis(px[1], top, height, fh),
        ))
    }
}

/// Plays the UI's presentation cues (Fixed rule 20) through the game's audio player: the sound the theme's cue table
/// names is looked up in the audio config's `events` like an event kind, so it plays with that entry's sound, bus and
/// volume, and a name the config does not map stays silent. Cues never reach the session.
#[cfg(feature = "audio")]
pub struct AudioCues<'a, B: audio::AudioBackend>(pub &'a mut audio::AudioPlayer<B>);

#[cfg(feature = "audio")]
impl<B: audio::AudioBackend> ui::CueSink for AudioCues<'_, B> {
    fn play(&mut self, sound: &str) {
        let record = game::replay::EventRecord {
            kind: sound.to_string(),
            id: 0,
            value: 0,
        };
        self.0.handle_event_records(&[record], 0.0, 1.0);
    }
}
