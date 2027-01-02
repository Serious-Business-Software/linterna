//! Unified per-tick input aggregator combining keyboard, mouse, and gamepads via `ActionMap`.

use crate::bindings::{Action, ActionMap, InputSource, MouseButton, PadButton};
use fixed::{Fx, Vec2Fx, WorldPos};
use game::d3::PointerMode3d;
use game::render::Viewport;
use game::{Inputs, MouseInput, PlayerInput, Space, buttons, mouse_buttons};
use render::present::Camera;
use std::collections::HashSet;
use winit::keyboard::KeyCode;

const WHEEL_PIXELS_PER_NOTCH: f32 = 16.0;

fn pad_bit(button: PadButton) -> u16 {
    let shift = match button {
        PadButton::South => 0,
        PadButton::East => 1,
        PadButton::West => 2,
        PadButton::North => 3,
        PadButton::DPadUp => 4,
        PadButton::DPadDown => 5,
        PadButton::DPadLeft => 6,
        PadButton::DPadRight => 7,
        PadButton::LeftBumper => 8,
        PadButton::RightBumper => 9,
        PadButton::LeftTrigger => 10,
        PadButton::RightTrigger => 11,
        PadButton::Start => 12,
        PadButton::Select => 13,
        PadButton::LeftThumb => 14,
        PadButton::RightThumb => 15,
    };
    1u16 << shift
}

fn mouse_bit(button: MouseButton) -> u8 {
    match button {
        MouseButton::Left => mouse_buttons::LEFT,
        MouseButton::Right => mouse_buttons::RIGHT,
        MouseButton::Middle => mouse_buttons::MIDDLE,
    }
}

/// Live button and left-stick state for one gamepad slot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadState {
    pub buttons: u16,
    pub left_stick: [f32; 2],
}

impl PadState {
    pub fn set_button(&mut self, button: PadButton, down: bool) {
        let bit = pad_bit(button);
        if down {
            self.buttons |= bit;
        } else {
            self.buttons &= !bit;
        }
    }

    pub fn is_down(&self, button: PadButton) -> bool {
        self.buttons & pad_bit(button) != 0
    }
}

/// Tracks held keys, mouse cursor/buttons/wheel, and 4 gamepad slots, producing deterministic `game::Inputs`.
#[derive(Clone, Debug)]
pub struct InputState {
    map: ActionMap,
    keys: HashSet<KeyCode>,
    cursor_px: [f32; 2],
    mouse_buttons: u8,
    wheel_frac: f32,
    mouse_seen: bool,
    cursor_inside: bool,
    look_pos: WorldPos,
    pads: [PadState; 4],
    /// The game's screen and the device's insets, which screen-space pointers map through (E5 rule 7).
    screen: game::ScreenSetup,
}

impl InputState {
    pub fn new(map: ActionMap) -> InputState {
        InputState {
            map,
            keys: HashSet::new(),
            cursor_px: [0.0, 0.0],
            mouse_buttons: 0,
            wheel_frac: 0.0,
            mouse_seen: false,
            cursor_inside: false,
            look_pos: WorldPos::default(),
            pads: [PadState::default(); 4],
            screen: game::ScreenSetup::default(),
        }
    }

    /// Maps screen-space pointers through `setup`'s frame onto its screen from now on; the landscape screen with
    /// no insets by default.
    pub fn set_screen(&mut self, setup: game::ScreenSetup) {
        self.screen = setup;
    }

    pub fn set_map(&mut self, map: ActionMap) {
        self.map = map;
    }

    pub fn map(&self) -> &ActionMap {
        &self.map
    }

    pub fn set_key(&mut self, code: KeyCode, down: bool) {
        if down {
            self.keys.insert(code);
        } else {
            self.keys.remove(&code);
        }
    }

    pub fn set_cursor_px(&mut self, px: [f32; 2]) {
        if px[0].is_finite() && px[1].is_finite() {
            self.cursor_px = px;
            self.mouse_seen = true;
            self.cursor_inside = true;
        }
    }

    pub fn set_mouse_button(&mut self, button: MouseButton, down: bool) {
        let bit = mouse_bit(button);
        if down {
            self.mouse_buttons |= bit;
        } else {
            self.mouse_buttons &= !bit;
        }
        self.mouse_seen = true;
    }

    pub fn add_wheel_lines(&mut self, lines: f32) {
        if lines.is_finite() {
            self.wheel_frac =
                (self.wheel_frac + lines).clamp(f32::from(i16::MIN), f32::from(i16::MAX));
            self.mouse_seen = true;
        }
    }

    pub fn add_wheel_pixels(&mut self, pixels: f32) {
        if pixels.is_finite() {
            self.wheel_frac = (self.wheel_frac + pixels / WHEEL_PIXELS_PER_NOTCH)
                .clamp(f32::from(i16::MIN), f32::from(i16::MAX));
            self.mouse_seen = true;
        }
    }

    /// Releases all held mouse buttons.
    pub fn clear_mouse_buttons(&mut self) {
        self.mouse_buttons = 0;
    }

    /// Discards accumulated scroll-wheel travel.
    pub fn clear_wheel(&mut self) {
        self.wheel_frac = 0.0;
    }

    /// Releases held mouse buttons and clears the screen pointer on cursor exit.
    pub fn cursor_left(&mut self) {
        self.clear_mouse_buttons();
        self.cursor_inside = false;
    }

    pub fn set_pad_button(&mut self, player: usize, button: PadButton, down: bool) {
        if let Some(pad) = self.pads.get_mut(player) {
            pad.set_button(button, down);
        }
    }

    pub fn set_pad_stick(&mut self, player: usize, axis: [f32; 2]) {
        if let Some(pad) = self.pads.get_mut(player) {
            pad.left_stick = [
                if axis[0].is_finite() {
                    axis[0].clamp(-1.0, 1.0)
                } else {
                    0.0
                },
                if axis[1].is_finite() {
                    axis[1].clamp(-1.0, 1.0)
                } else {
                    0.0
                },
            ];
        }
    }

    pub fn clear_pad(&mut self, player: usize) {
        if let Some(pad) = self.pads.get_mut(player) {
            *pad = PadState::default();
        }
    }

    /// Clears held buttons and stick axes for every gamepad slot.
    pub fn clear_all_pads(&mut self) {
        self.pads = [PadState::default(); 4];
    }

    /// Releases held keys, mouse buttons, and pending wheel fractions on window focus loss.
    pub fn clear_focus(&mut self) {
        self.keys.clear();
        self.cursor_left();
        self.wheel_frac = 0.0;
    }

    fn source_down(&self, player: usize, src: InputSource) -> bool {
        match src {
            InputSource::Key(code) => self.keys.contains(&code),
            InputSource::Mouse(btn) => self.mouse_buttons & mouse_bit(btn) != 0,
            InputSource::Pad(btn) => self.pads.get(player).is_some_and(|p| p.is_down(btn)),
        }
    }

    fn action_down(&self, player: usize, action: Action) -> bool {
        self.map
            .sources(player, action)
            .iter()
            .any(|&src| self.source_down(player, src))
    }

    pub fn add_raw_mouse_delta(&mut self, delta: [f32; 2]) {
        if delta[0].is_finite() && delta[1].is_finite() {
            let dx = (f64::from(delta[0]) * 32.0).round() as i32;
            let dy = (-f64::from(delta[1]) * 32.0).round() as i32;
            self.look_pos = self.look_pos.offset(Vec2Fx::new(Fx(dx), Fx(dy))).rebase();
            self.mouse_seen = true;
        }
    }

    pub fn take_tick_inputs_3d(
        &mut self,
        camera: &Camera,
        viewport: [u32; 2],
        space: Space,
        pointer_3d: Option<PointerMode3d>,
        locked: bool,
    ) -> Inputs {
        let mut out = self.take_tick_inputs_in(camera, viewport, space);
        match pointer_3d {
            None => {}
            Some(PointerMode3d::ViewPlane { viewport: vp3 }) => {
                let wheel = out.mouse.map_or(0, |m| m.wheel);
                let pos = self
                    .cursor_inside
                    .then(|| view_plane_pos(self.cursor_px, viewport, vp3))
                    .flatten();
                out.mouse = pos.map(|pos| {
                    MouseInput {
                        pos,
                        buttons: self.mouse_buttons,
                        wheel,
                    }
                    .clamped()
                });
            }
            Some(PointerMode3d::LockedLook) => {
                let wheel = out.mouse.map_or(0, |m| m.wheel);
                out.mouse = locked.then(|| {
                    MouseInput {
                        pos: self.look_pos,
                        buttons: self.mouse_buttons,
                        wheel,
                    }
                    .clamped()
                });
            }
        }
        out
    }

    /// Snapshots one tick's `Inputs`, draining integer scroll-wheel notches and converting cursor to world space.
    pub fn take_tick_inputs(&mut self, camera: &Camera, viewport: [u32; 2]) -> Inputs {
        self.take_tick_inputs_in(camera, viewport, Space::World)
    }

    /// Snapshots one tick's inputs in the chosen mouse space. In screen space the letterbox
    /// bars report position (-1, -1) so button transitions are still recorded there.
    pub fn take_tick_inputs_in(
        &mut self,
        camera: &Camera,
        viewport: [u32; 2],
        space: Space,
    ) -> Inputs {
        let dz = self.map.deadzone();
        let stick_dir = |v: f32| -> i8 {
            if v > dz {
                1
            } else if v < -dz {
                -1
            } else {
                0
            }
        };

        let mut players = [PlayerInput::default(); 4];
        for (p, slot) in players.iter_mut().enumerate() {
            let dig_x = i8::from(self.action_down(p, Action::MoveRight))
                - i8::from(self.action_down(p, Action::MoveLeft));
            let dig_y = i8::from(self.action_down(p, Action::MoveUp))
                - i8::from(self.action_down(p, Action::MoveDown));
            let stick = self.pads[p].left_stick;
            let axis = [
                (dig_x + stick_dir(stick[0])).clamp(-1, 1),
                (dig_y + stick_dir(stick[1])).clamp(-1, 1),
            ];
            let mut btns = 0u16;
            for (action, bit) in [
                (Action::Action, buttons::ACTION),
                (Action::Start, buttons::START),
                (Action::Back, buttons::BACK),
                (Action::Secondary, buttons::SECONDARY),
                (Action::Run, buttons::RUN),
                (Action::Interact, buttons::INTERACT),
                (Action::Sleep, buttons::SLEEP),
                (Action::ShoulderLeft, buttons::SHOULDER_L),
                (Action::ShoulderRight, buttons::SHOULDER_R),
            ] {
                if self.action_down(p, action) {
                    btns |= bit;
                }
            }
            *slot = PlayerInput {
                axis,
                buttons: btns,
            };
        }

        let mouse = if self.mouse_seen {
            let notches = self.wheel_frac.trunc();
            self.wheel_frac -= notches;
            let wheel = notches.clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16;
            let pos = match space {
                Space::World => Some(
                    camera
                        .screen_to_world(self.cursor_px, viewport)
                        .unwrap_or(camera.center),
                ),
                Space::Screen if self.cursor_inside => {
                    screen_pointer(self.cursor_px, viewport, &self.screen)
                }
                Space::Screen => None,
            };
            pos.map(|pos| {
                MouseInput {
                    pos,
                    buttons: self.mouse_buttons,
                    wheel,
                }
                .clamped()
            })
        } else {
            None
        };

        Inputs {
            players,
            mouse,
            ..Inputs::default()
        }
    }
}

/// Quantizes the physical cursor to Q16 pixels and scales it through the placed frame of `setup`.
fn screen_pointer(
    cursor: [f32; 2],
    viewport: [u32; 2],
    setup: &game::ScreenSetup,
) -> Option<WorldPos> {
    let [left, top, width, height] = setup.place(viewport).rect;
    let [fw, fh] = setup.screen.size.map(i32::from);
    if width == 0 || height == 0 {
        return None;
    }
    let axis = |pixel: f32, start: u32, extent: u32, virtual_size: i32| {
        let scale = Fx::ONE.raw();
        let pixel = (f64::from(pixel) * f64::from(scale)).floor() as i64;
        let raw = pixel.checked_sub(i64::from(start) * i64::from(scale))?;
        let extent = i64::from(extent) * i64::from(scale);
        if !(0..extent).contains(&raw) {
            return None;
        }
        let scaled = i128::from(raw) * i128::from(Fx::from_int(virtual_size).raw());
        Some(Fx((scaled / i128::from(extent)) as i32))
    };
    let x = axis(cursor[0], left, width, fw);
    let y = axis(cursor[1], top, height, fh);
    let (x, y) = x.zip(y).unwrap_or((Fx::from_int(-1), Fx::from_int(-1)));
    Some(WorldPos::from_units(x, y))
}

#[derive(Default)]
pub struct OnlinePointer {
    pub focused: bool,
    pub cursor_locked: bool,
    pub look_pos: WorldPos,
    pub cursor_px: Option<[f32; 2]>,
    pub buttons: u8,
}

impl OnlinePointer {
    pub fn feed_delta(&mut self, dx: f64, dy: f64) {
        if dx.is_finite() && dy.is_finite() {
            let (ix, iy) = ((dx * 32.0).round() as i32, (-dy * 32.0).round() as i32);
            self.look_pos = self.look_pos.offset(Vec2Fx::new(Fx(ix), Fx(iy))).rebase();
        }
    }

    pub fn set_button(&mut self, button: winit::event::MouseButton, down: bool) {
        use winit::event::MouseButton as B;
        let bit = match button {
            B::Left => mouse_buttons::LEFT,
            B::Right => mouse_buttons::RIGHT,
            B::Middle => mouse_buttons::MIDDLE,
            _ => return,
        };
        if down {
            self.buttons |= bit;
        } else {
            self.buttons &= !bit;
        }
    }

    pub fn mouse_for(
        &self,
        mode: Option<PointerMode3d>,
        locked: bool,
        size: [u32; 2],
    ) -> Option<MouseInput> {
        let pos = match mode? {
            PointerMode3d::LockedLook => locked.then_some(self.look_pos)?,
            PointerMode3d::ViewPlane { viewport } => {
                view_plane_pos(self.cursor_px?, size, viewport)?
            }
        };
        Some(
            MouseInput {
                pos,
                buttons: self.buttons,
                wheel: 0,
            }
            .clamped(),
        )
    }
}

fn view_plane_pos(px: [f32; 2], target: [u32; 2], vp: Viewport) -> Option<WorldPos> {
    let [vx, vy, vw, vh] = vp.pixels(target)?;
    let cx = (f64::from(px[0]) * 65536.0).round() as i128;
    let cy = (f64::from(px[1]) * 65536.0).round() as i128;
    let (vx, vy, vw, vh) = (
        i128::from(vx),
        i128::from(vy),
        i128::from(vw),
        i128::from(vh),
    );
    let x = ((2 * (cx - (vx << 16)) - (vw << 16)) / vh) as i32;
    let y = (((vh << 16) - 2 * (cy - (vy << 16))) / vh) as i32;
    Some(WorldPos::from_units(Fx(x), Fx(y)))
}
