//! What of a frame's host events is the panel's and what the game may see (rule 22).

use super::ToolPanel;
use super::keys::Run;
use crate::input::{DeviceEvent, HostEvent, KeyCode, MouseButton, TextEvent, TouchPhase};
use crate::launch::{HostClock, LiveSession, ProfileStore};
use crate::ui_feed::UiFeed;
use game::{Game, Inputs, TickCtx, UiAction};

/// The most actions one press can lead to: the longest typed number, in pieces.
const ACTIONS: usize = 8;

/// Who has which pointer, touch and key.
#[derive(Default)]
pub(super) struct Input {
    pub feed: UiFeed,
    /// Whether the pointer is over the panel.
    over: bool,
    /// Buttons and touches that went down on the panel, which has them until they are let go.
    buttons: Vec<MouseButton>,
    touches: Vec<u64>,
    /// Keys the game saw go down, and keys whose release it will not see.
    pub seen: Vec<KeyCode>,
    pub hidden: Vec<KeyCode>,
    /// Whether the panel has the keyboard, what the last key asks for, and an arrow key that changes a value.
    pub keys: bool,
    pub action: Option<UiAction>,
    pub run: Option<Run>,
    /// Whether the keys were the panel's when it last resolved.
    owned: bool,
    /// Whether a number is being typed, and nothing has been typed yet.
    pub typing: bool,
    untouched: bool,
    /// The last key that went down was the panel's, so the text it types is too.
    text: bool,
    /// The last key that went down did so before the typing began, so the text it types is not part of the number.
    pub(super) early: bool,
}

impl Input {
    /// Whether a button, a finger or an arrow key that changes a value is still down.
    pub fn pressing(&self) -> bool {
        self.run.is_some() || !self.buttons.is_empty() || !self.touches.is_empty()
    }

    fn give(&mut self, event: &HostEvent) {
        self.feed.ingest(std::slice::from_ref(event), self.typing);
    }

    fn key(&mut self, key: KeyCode) {
        self.give(&HostEvent::Device(DeviceEvent::Key(key, true)));
    }
}

impl<G: Game> ToolPanel<G> {
    fn hits(&self, px: [f32; 2]) -> bool {
        let Some(at) = self.input.feed.project(px) else {
            return false;
        };
        let (at, screen) = ([at.x, at.y], self.host.env.screen.size);
        let left = match self.prefs.prefs().side {
            tools::Side::Left => 0,
            tools::Side::Right => screen[0] - self.width(),
        };
        let inside = |v: fixed::Fx, from: u16, size: u16| {
            let from = i32::from(from);
            (from..from + i32::from(size)).contains(&(v.raw() >> 16))
        };
        inside(at[0], left, self.width()) && inside(at[1], 0, screen[1])
    }

    /// Takes one event, and passes it to `game` if the game may see it. `true` when the panel has to act on it before
    /// the next one: a press and its release may be in one frame.
    pub(super) fn route(&mut self, event: &HostEvent, game: &mut Vec<HostEvent>) -> bool {
        let typing = self.input.typing;
        let input = &mut self.input;
        let owned = typing || input.keys;
        let mine = match event {
            HostEvent::Device(device) => match *device {
                DeviceEvent::Pointer(px) => {
                    let held = !input.buttons.is_empty();
                    input.give(event);
                    self.input.over = self.hits(px);
                    if !self.input.over && !held {
                        game.push(event.clone());
                    }
                    return false;
                }
                DeviceEvent::PointerLeft => {
                    input.over = false;
                    input.give(event);
                    game.push(event.clone());
                    return !self.input.buttons.is_empty();
                }
                DeviceEvent::RawMouseDelta(_)
                | DeviceEvent::WheelLines(_)
                | DeviceEvent::WheelPixels(_) => {
                    let mine = input.over || !input.buttons.is_empty();
                    match mine {
                        true => input.give(event),
                        false => game.push(event.clone()),
                    }
                    return false;
                }
                DeviceEvent::MouseButton(button, true) => {
                    if input.over {
                        input.buttons.push(button);
                    }
                    input.over
                }
                DeviceEvent::MouseButton(button, false) => {
                    let held = input.buttons.len();
                    input.buttons.retain(|b| *b != button);
                    input.buttons.len() < held
                }
                DeviceEvent::Touch { id, phase, px } => {
                    let on = phase == TouchPhase::Start && self.hits(px);
                    let input = &mut self.input;
                    if on {
                        input.touches.push(id);
                    }
                    let mine = input.touches.contains(&id);
                    if matches!(phase, TouchPhase::End | TouchPhase::Cancel) {
                        input.touches.retain(|t| *t != id);
                    }
                    mine
                }
                DeviceEvent::Key(key, true) => {
                    (input.text, input.early, input.run) = (owned, !typing, None);
                    let keys = if owned {
                        &mut input.hidden
                    } else {
                        &mut input.seen
                    };
                    keys.push(key);
                    input.untouched &= !typing || key != KeyCode::Backspace;
                    if owned && !typing {
                        self.pressed(key);
                    }
                    owned
                }
                DeviceEvent::Key(key, false) => {
                    let mine = input.hidden.contains(&key);
                    input.hidden.retain(|k| *k != key);
                    input.seen.retain(|k| *k != key);
                    input.run.take_if(|run| run.key == key);
                    mine
                }
                DeviceEvent::Focus(false) => {
                    *input = Input {
                        feed: std::mem::take(&mut input.feed),
                        keys: input.keys,
                        ..Input::default()
                    };
                    input.give(event);
                    input.feed.take_blur();
                    self.host.blur();
                    game.push(event.clone());
                    return true;
                }
                _ => false,
            },
            HostEvent::Text(TextEvent::Commit(text)) if typing => {
                // Enter, Escape and Backspace may come with a control character as their text.
                let text: String = text.chars().filter(|c| !c.is_control()).collect();
                if text.is_empty() || input.early {
                    return false;
                }
                // A number typed into the field replaces the one shown there; Backspace edits that one.
                if std::mem::take(&mut input.untouched) {
                    let shown = self.host.view().edit().map_or(0, |(_, text, _)| text.len());
                    (0..shown).for_each(|_| input.key(KeyCode::Backspace));
                }
                input.give(&HostEvent::Text(TextEvent::Commit(text)));
                return false;
            }
            HostEvent::Text(_) if typing => {
                input.give(event);
                return false;
            }
            HostEvent::Text(_) => {
                if !input.text && !input.keys {
                    game.push(event.clone());
                }
                return false;
            }
            HostEvent::Viewport(_) | HostEvent::Capture(_) => false,
        };
        let pressed = matches!(
            event,
            HostEvent::Device(
                DeviceEvent::MouseButton(_, true)
                    | DeviceEvent::Touch {
                        phase: TouchPhase::Start,
                        ..
                    }
            )
        );
        // Text that comes after a press is not from a key before it.
        self.input.early &= !pressed;
        if typing && pressed {
            // A press anywhere ends the typing, as Enter does.
            self.input.key(KeyCode::Enter);
        }
        match mine {
            true => self.input.give(event),
            false => game.push(event.clone()),
        }
        mine || (typing && pressed)
    }

    /// Resolves what the panel was given and acts on it.
    pub(super) fn resolve<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        game: &mut Vec<HostEvent>,
    ) {
        self.repeat(live);
        let mut fed = self.input.feed.take_tick();
        for _ in 0..ACTIONS {
            let mut inputs = Inputs {
                ui: self.input.action.take(),
                ..Inputs::default()
            };
            let (tree, camera) = (&self.tree, &super::CAMERA);
            let (touches, text) = (&fed.touches, &fed.text);
            self.host
                .resolve(tree, camera, fed.pointer, touches, text, &mut inputs);
            fed.pointer.wheel = 0;
            (fed.touches, fed.text) = Default::default();
            let Some(action) = inputs.ui else {
                break;
            };
            let mut ctx = TickCtx::new(0, 0);
            let done = self.state.apply(&self.tree, Some(action), &mut ctx);
            if let Some(event) = done {
                self.act(live, event);
            }
            self.refresh(live);
        }
        if !self.input.pressing() {
            self.let_go(live);
        }
        let typing = self.host.editing();
        self.input.untouched |= typing && !self.input.typing;
        self.input.typing = typing;
        let owned = typing || self.input.keys;
        if owned && !self.input.owned {
            // The game sees every key it holds let go, and none until it has the keys back.
            for key in std::mem::take(&mut self.input.seen) {
                game.push(HostEvent::Device(DeviceEvent::Key(key, false)));
                self.input.hidden.push(key);
            }
        }
        self.input.owned = owned;
    }
}
