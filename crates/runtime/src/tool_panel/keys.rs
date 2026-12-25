//! The panel by keyboard alone. The keys are the game's until [`ToolPanel::take_keys`], and again after Escape.

use super::ToolPanel;
use crate::input::{HostEvent, KeyCode};
use crate::launch::{HostClock, LiveSession, ProfileStore};
use game::{Game, ScreenSetup, UiAction, UiDir};
use std::time::Duration;
use ui::Resolver;

/// How long an arrow key is held before it repeats, and the time between repeats.
const HOLD: Duration = Duration::from_millis(400);
const REPEAT: Duration = Duration::from_millis(50);

/// An arrow key held on a slider or number: one edit until it is let go (rule 6).
pub(super) struct Run {
    pub key: KeyCode,
    block: usize,
    by: i32,
    next: Duration,
}

impl<G: Game> ToolPanel<G> {
    /// Gives the keyboard to the panel, or back to the game, from the next frame on. With it, arrows and Tab move the
    /// focus, left and right change a slider or number (ten steps with Shift), Enter and Space press, and Escape gives
    /// the keyboard back. The game sees the keys it holds let go and none pressed meanwhile.
    pub fn take_keys(&mut self, panel: bool) {
        self.input.keys = panel;
        self.input.run.take_if(|_| !panel);
        let first = self.tree.focus_order().first().copied();
        if let (true, None, Some(id)) = (panel, self.tree.focus(), first) {
            self.input.action = Some(UiAction::Focus(id));
        }
    }

    pub fn has_keys(&self) -> bool {
        self.input.keys
    }

    /// Lays out on `setup`'s screen and maps pointers through its frame from the next frame on.
    pub fn set_screen(&mut self, setup: ScreenSetup) {
        self.input.feed.set_screen(setup);
        self.host.env.screen = setup.screen;
    }

    /// What is held as the panel opens: where the pointer is, if it is over the window, and the keys that are down.
    pub fn holding(&mut self, pointer: Option<[f32; 2]>, viewport: [u32; 2], keys: Vec<KeyCode>) {
        self.input.feed.set_viewport(viewport);
        if let Some(px) = pointer {
            self.route(
                &HostEvent::Device(crate::input::DeviceEvent::Pointer(px)),
                &mut Vec::new(),
            );
        }
        self.input.seen = keys;
    }

    /// A key that went down while the panel has the keyboard and no number is typed.
    pub(super) fn pressed(&mut self, key: KeyCode) {
        let shift = [KeyCode::ShiftLeft, KeyCode::ShiftRight];
        let shift = shift.iter().any(|key| self.input.hidden.contains(key));
        let focus = self.tree.focus();
        let dir = match key {
            KeyCode::ArrowUp => UiDir::Up,
            KeyCode::ArrowDown => UiDir::Down,
            KeyCode::ArrowLeft => UiDir::Left,
            KeyCode::ArrowRight => UiDir::Right,
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                self.input.action = focus.map(UiAction::Activate);
                return;
            }
            KeyCode::Tab => {
                let order = self.tree.focus_order();
                let at = order.iter().position(|id| Some(*id) == focus);
                let by = if shift { order.len().max(1) - 1 } else { 1 };
                let next = at.map_or(0, |at| (at + by) % order.len());
                self.input.action = order.get(next).copied().map(UiAction::Focus);
                return;
            }
            KeyCode::Escape => {
                self.input.keys = false;
                return;
            }
            _ => return,
        };
        let block = (0..self.values.len()).find(|&i| Some(super::control(i)) == focus);
        let by = i32::from(dir == UiDir::Right) - i32::from(dir == UiDir::Left);
        if let Some(block) = block.filter(|&i| by != 0 && self.tool.blocks[i].units().is_some()) {
            let by = if shift { by * 10 } else { by };
            let next = Duration::ZERO;
            self.input.run = Some(Run {
                key,
                block,
                by,
                next,
            });
            return;
        }
        let (layout, _) = self.host.layout(&self.tree, &super::CAMERA);
        self.input.action = Resolver::navigate(&self.tree, &layout, dir);
    }

    /// Changes the value an arrow key is held on: as it goes down, and again as it repeats.
    pub(super) fn repeat<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
    ) {
        let time = self.last.unwrap_or_default();
        let Some(run) = self.input.run.as_mut().filter(|run| time >= run.next) else {
            return;
        };
        let first = run.next == Duration::ZERO;
        run.next = time + if first { HOLD } else { REPEAT };
        let (i, by) = (run.block, run.by);
        if let Some(value) = self.stepped(i, by) {
            self.moved(live, i, value);
            self.refresh(live);
        }
    }
}
