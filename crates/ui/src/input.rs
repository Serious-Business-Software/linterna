//! Input resolution (Fixed rules 10 to 12): what the input layer saw for one due tick, turned into at most one
//! semantic `UiAction` for the simulation, with the controls the UI used cleared from the recorded input. Hover,
//! presses and everything else presentational go to the `UiView` and to cues, never to `Inputs`.

mod nav;
mod pointer;
mod present;
mod text;
mod touch;

use crate::{Layout, UiEnv, UiView};
use fixed::Vec2Fx;
use game::widget::UiTree;
use game::{Inputs, PlayerInput, UiAction, UiDir, WidgetId};
use std::collections::VecDeque;

/// The mouse as the input layer saw it this tick, in Q16 virtual screen pixels (input contract rule 4). `pos` is
/// `None` when the pointer is outside the window; a position in the letterbox bars is outside the virtual screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UiPointer {
    pub pos: Option<Vec2Fx>,
    /// `game::mouse_buttons` bits held this tick.
    pub buttons: u8,
    pub wheel: i16,
}

/// A touch contact's phase, as the input layer reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchPhase {
    Start,
    Move,
    End,
    Cancel,
}

/// One touch contact event this tick, in Q16 virtual screen pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiTouch {
    pub id: u64,
    pub phase: TouchPhase,
    pub pos: Vec2Fx,
}

/// Text the host routes to a focused text field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextEvent {
    /// IME composition in progress: shown, never recorded.
    Preedit(String),
    /// Text the platform committed into the field's edit buffer.
    Commit(String),
    /// Backspace: the last character of the buffer goes.
    Erase,
    /// Enter: the buffer is recorded and editing ends.
    Submit,
    /// Escape: the buffer is dropped and editing ends.
    Cancel,
}

/// Presentation feedback for the host's audio and effects; never part of the simulation (Fixed rule 20).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiCue {
    Hover(WidgetId),
    DragStart(WidgetId),
    DropRejected(WidgetId),
    Scroll(WidgetId),
}

/// Turns device input into recorded UI actions, one per due tick. Keeps the action queue and the press, drag and
/// repeat tracking between ticks. Host-side only: never serialized, never hashed.
#[derive(Clone, Debug)]
pub struct Resolver {
    queue: VecDeque<UiAction>,
    mouse: pointer::Mouse,
    repeat: nav::Repeat,
    /// Player one's buttons last tick.
    buttons: u16,
    /// Player one's buttons the UI has taken, which the game does not get until each is let go.
    taken: u16,
    touch: touch::Touch,
    /// The text field being edited.
    editing: Option<WidgetId>,
    /// Cues for actions a full queue dropped this tick.
    dropped: Vec<UiCue>,
    /// Ticks a touch is held still before its tooltip and drag: 300 ms at the tick rate.
    hold: u32,
}

impl Default for Resolver {
    fn default() -> Resolver {
        Resolver::new()
    }
}

/// What one `resolve` call works against.
pub(crate) struct Cx<'a> {
    pub tree: &'a UiTree,
    pub layout: &'a Layout,
    pub cues: Vec<UiCue>,
}

impl Resolver {
    /// A resolver for a game ticking 60 times a second.
    pub fn new() -> Resolver {
        Resolver::with_tick_rate(60)
    }

    /// A resolver for a game ticking `hz` times a second, which sets how many ticks make the 300 ms hold.
    pub fn with_tick_rate(hz: u32) -> Resolver {
        Resolver {
            queue: VecDeque::new(),
            mouse: pointer::Mouse::default(),
            repeat: nav::Repeat::default(),
            buttons: 0,
            taken: 0,
            touch: touch::Touch::default(),
            editing: None,
            dropped: Vec::new(),
            hold: (300 * hz.max(1)).div_ceil(1000),
        }
    }

    /// Resolves one due tick against the tree and layout of the pre-tick state. An action already in
    /// `inputs.ui` (an agent's) is queued first; then `inputs.ui` takes the oldest queued action, and the mouse
    /// buttons and controls the UI consumed are cleared from `inputs` (Fixed rule 10).
    #[allow(clippy::too_many_arguments)]
    pub fn resolve(
        &mut self,
        tree: &UiTree,
        layout: &Layout,
        env: &UiEnv,
        view: &mut UiView,
        pointer: UiPointer,
        touches: &[UiTouch],
        text: &[TextEvent],
        inputs: &mut Inputs,
    ) -> Vec<UiCue> {
        let mut cx = Cx {
            tree,
            layout,
            cues: Vec::new(),
        };
        view.saw(tree, layout, env);
        if let Some(action) = inputs.ui.take() {
            self.push(action);
        }
        let mut found = Vec::new();
        present::hover(&mut cx, view, pointer);
        present::wheel(&mut cx, view, pointer);
        self.mouse.resolve(&mut cx, view, pointer, &mut found);
        self.touch
            .resolve(&mut cx, view, self.hold, touches, &mut found);
        view.pressed = self.mouse.pressing(&cx, pointer).or(self.touch.pressing());
        if let Some(mouse) = inputs.mouse.as_mut() {
            mouse.buttons &= !self.mouse.consumed();
        }
        for action in found {
            self.push(action);
        }
        self.keys(tree, layout, env, inputs);
        if self.text(tree, view, text) {
            self.taken = self.buttons;
            inputs.players[0] = PlayerInput::default();
        }
        present::keep_visible(&cx, view, self.focus(tree));
        inputs.ui = self.queue.pop_front();
        cx.cues.append(&mut self.dropped);
        cx.cues
    }

    /// One due tick with no widgets on the screen. What the player holds is kept track of, so the press that closed
    /// the last menu does not reach the game, and the one that opens the next menu does nothing in it.
    pub fn idle(&mut self, view: &mut UiView, pointer: UiPointer, inputs: &mut Inputs) {
        self.follow(inputs);
        self.mouse.idle(pointer.buttons);
        if let Some(mouse) = inputs.mouse.as_mut() {
            mouse.buttons &= !self.mouse.consumed();
        }
        self.touch = touch::Touch::default();
        self.editing = None;
        view.edit = None;
        view.drag = None;
        view.tooltip = None;
        view.pressed = None;
    }

    /// The window lost focus: the queue, presses, drags, repeats and the tooltip are cleared.
    pub fn blur(&mut self, view: &mut UiView) {
        *self = Resolver {
            hold: self.hold,
            ..Resolver::new()
        };
        view.tooltip = None;
        view.drag = None;
        view.edit = None;
        view.hover = None;
        view.pressed = None;
    }

    /// Agent sugar: what a press of `dir` would record from the tree's focus on `layout` (Fixed rule 11): another tab on a
    /// focused tabs widget, else the `Focus` it moves to, or `None` when it would move nothing.
    pub fn navigate(tree: &UiTree, layout: &Layout, dir: UiDir) -> Option<UiAction> {
        let focus = tree.focus();
        let tabs = focus.and_then(|id| Some((id, tree.get(id)?.value)));
        if let Some(set) = tabs.and_then(|(id, now)| nav::turn(tree, id, now, dir)) {
            return Some(set);
        }
        nav::search(tree, layout, focus, dir)
            .filter(|&to| Some(to) != focus)
            .map(UiAction::Focus)
    }

    /// Actions waiting for later ticks.
    pub fn queued(&self) -> usize {
        self.queue.len()
    }

    /// Matches `Resolver::focus`: the target of the last queued `Focus`, `Activate`, or `Alternate` action.
    pub fn pending_focus(&self) -> Option<WidgetId> {
        self.queue.iter().rev().find_map(|a| match *a {
            UiAction::Focus(id) | UiAction::Activate(id) | UiAction::Alternate(id) => Some(id),
            _ => None,
        })
    }

    /// The focus once every queued action has applied: the last queued action that sets it, else the tree's.
    fn focus(&self, tree: &UiTree) -> Option<WidgetId> {
        self.pending_focus().or(tree.focus())
    }

    /// Index of a queued action `action` may overwrite in place (keeping `Focus` clear fences before `Text`).
    fn merge_index(&self, action: UiAction) -> Option<usize> {
        match action {
            UiAction::Focus(_) => {
                let start = self
                    .queue
                    .iter()
                    .rposition(|a| matches!(a, UiAction::Text { .. }))
                    .map_or(0, |t| t + 1);
                self.queue
                    .iter()
                    .enumerate()
                    .skip(start)
                    .find_map(|(i, a)| matches!(a, UiAction::Focus(_)).then_some(i))
            }
            UiAction::Set(id, _) => self
                .queue
                .iter()
                .position(|a| matches!(a, UiAction::Set(b, _) if *b == id)),
            _ => None,
        }
    }

    /// Queues a non-text action, returning `DropRejected` directly when the 16-entry queue is full.
    pub fn queue_a11y_action(&mut self, action: UiAction) -> Option<UiCue> {
        if let Some(i) = self.merge_index(action) {
            self.queue[i] = action;
        } else if self.queue.len() < QUEUE {
            self.queue.push_back(action);
        } else {
            return Some(UiCue::DropRejected(target(action)));
        }
        None
    }

    /// Replaces a text field's text atomically; returns `DropRejected` without mutating state if full.
    pub fn queue_a11y_text(
        &mut self,
        field: WidgetId,
        chunks: &[UiAction],
        clear_pending: bool,
        view: &mut UiView,
    ) -> Option<UiCue> {
        let is_field_text =
            |a: &UiAction| matches!(a, UiAction::Text { field: f, .. } if *f == field);
        let kept = self.queue.iter().filter(|a| !is_field_text(a)).count();
        if kept + chunks.len() + usize::from(clear_pending) > QUEUE {
            return Some(UiCue::DropRejected(field));
        }
        self.queue.retain(|a| !is_field_text(a));
        if clear_pending {
            self.queue.push_back(UiAction::Focus(field));
        }
        self.queue.extend(chunks.iter().copied());
        if self.editing == Some(field) {
            self.editing = None;
        }
        if view.edit.as_ref().is_some_and(|(id, _, _)| *id == field) {
            view.edit = None;
        }
        None
    }

    /// Queues `action` by Fixed rule 12, recording `DropRejected` into `self.dropped` when full.
    fn push(&mut self, action: UiAction) {
        if let Some(cue) = self.queue_a11y_action(action) {
            self.dropped.push(cue);
        }
    }
}

/// The widget an agent names by key: `key` for index 0, or `key#index`; `None` when the index is not a number.
pub fn named(name: &str) -> Option<WidgetId> {
    match name.rsplit_once('#') {
        Some((key, index)) => Some(WidgetId::of(key, index.parse().ok()?)),
        None => Some(WidgetId::of(name, 0)),
    }
}

/// The most actions waiting at once.
const QUEUE: usize = 16;

/// The widget an action names; `Back` names none and gives the default id.
fn target(action: UiAction) -> WidgetId {
    match action {
        UiAction::Focus(id)
        | UiAction::Activate(id)
        | UiAction::Alternate(id)
        | UiAction::Set(id, _)
        | UiAction::Move { from: id, .. }
        | UiAction::Text { field: id, .. } => id,
        UiAction::Back => WidgetId::default(),
    }
}
