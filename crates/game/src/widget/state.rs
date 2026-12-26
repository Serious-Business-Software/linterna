//! Turning a checked UI action into one event and one simulation event (Fixed rules 5 and 6).

use super::{Role, UiState, UiTree};
use crate::prelude::*;
use crate::{Game, Inputs, StateHasher, TickCtx, UiAction, WidgetId};

/// What an accepted UI action did, for the game to act on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiEvent {
    Focused(WidgetId),
    Activated(WidgetId),
    Alternate(WidgetId),
    Changed { id: WidgetId, value: i32 },
    Picked(WidgetId),
    Moved { from: WidgetId, to: WidgetId },
    PutDown(WidgetId),
    EditStarted(WidgetId),
    TextCommitted { id: WidgetId, text: String },
    Back { scope: Option<WidgetId> },
}

impl UiEvent {
    /// The simulation event's kind, widget id and value: `ui.change` carries the value, every other kind 0.
    fn sim(&self) -> (&'static str, WidgetId, i32) {
        match self {
            UiEvent::Focused(id) => ("ui.focus", *id, 0),
            UiEvent::Activated(id) => ("ui.activate", *id, 0),
            UiEvent::Alternate(id) => ("ui.alternate", *id, 0),
            UiEvent::Changed { id, value } => ("ui.change", *id, *value),
            UiEvent::Picked(id) => ("ui.pick", *id, 0),
            UiEvent::Moved { to, .. } => ("ui.move", *to, 0),
            UiEvent::PutDown(id) => ("ui.put_down", *id, 0),
            UiEvent::EditStarted(id) => ("ui.edit", *id, 0),
            UiEvent::TextCommitted { id, .. } => ("ui.text", *id, 0),
            UiEvent::Back { scope } => ("ui.back", scope.unwrap_or_default(), 0),
        }
    }
}

/// `text` cut to at most `max` bytes at a character boundary.
fn truncate(mut text: String, max: usize) -> String {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text
}

fn write_id(h: &mut StateHasher, id: Option<WidgetId>) {
    match id {
        None => h.write_u32(0),
        Some(id) => {
            h.write_u32(1);
            h.write_u32(id.0);
        }
    }
}

impl UiState {
    /// Repairs focus and the held slot (Fixed rule 6), then turns the action, if the tree accepts it, into exactly
    /// one event (Fixed rule 5), emitted through `ctx` with the widget id as its id. An activation the rule ignores
    /// (an empty slot with nothing held, or a slot that does not accept the held item) gives `None`.
    pub fn apply(
        &mut self,
        tree: &UiTree,
        action: Option<UiAction>,
        ctx: &mut TickCtx,
    ) -> Option<UiEvent> {
        self.focus = tree.repair_focus(self.focus);
        self.held = tree.repair_held(self.held);
        let action = tree.check(action?).ok()?;
        let pending = match (&action, self.text.take()) {
            (UiAction::Text { field, .. }, Some((id, text))) if id == *field => text,
            _ => String::new(),
        };
        let event = self.event(tree, action, pending)?;
        let (kind, id, value) = event.sim();
        ctx.emit(kind, id.0, value);
        Some(event)
    }

    fn event(&mut self, tree: &UiTree, action: UiAction, mut pending: String) -> Option<UiEvent> {
        if let UiAction::Activate(id) | UiAction::Alternate(id) = action {
            self.focus = Some(id);
        }
        Some(match action {
            UiAction::Focus(id) => {
                self.focus = Some(id);
                UiEvent::Focused(id)
            }
            UiAction::Alternate(id) => UiEvent::Alternate(id),
            UiAction::Set(id, value) => UiEvent::Changed { id, value },
            UiAction::Move { from, to } => {
                self.held = None;
                UiEvent::Moved { from, to }
            }
            UiAction::Back => match self.held.take() {
                Some(id) => UiEvent::PutDown(id),
                None => UiEvent::Back {
                    scope: tree.scope(),
                },
            },
            UiAction::Text { field, chunk, last } => {
                pending.push_str(chunk.as_str());
                if !last {
                    self.text = Some((field, pending));
                    return None;
                }
                let max = tree.get(field).map_or(0, |w| usize::from(w.max_bytes));
                UiEvent::TextCommitted {
                    id: field,
                    text: truncate(pending, max),
                }
            }
            UiAction::Activate(id) => {
                let w = tree.get(id)?;
                match w.role {
                    Role::Toggle => UiEvent::Changed {
                        id,
                        value: i32::from(w.value == 0),
                    },
                    Role::TextField => UiEvent::EditStarted(id),
                    Role::Slot => match (self.held, w.slot) {
                        (None, Some(_)) => {
                            self.held = Some(id);
                            UiEvent::Picked(id)
                        }
                        (Some(from), _) if from != id => {
                            let tags = tree.get(from)?.slot?.tags;
                            if w.accepts & tags == 0 {
                                return None;
                            }
                            self.held = None;
                            UiEvent::Moved { from, to: id }
                        }
                        _ => return None,
                    },
                    _ => UiEvent::Activated(id),
                }
            }
        })
    }

    /// Folds the focus, the held slot and any pending text into `h`, in that order.
    pub fn hash_into(&self, h: &mut StateHasher) {
        write_id(h, self.focus);
        write_id(h, self.held);
        match &self.text {
            None => h.write_u32(0),
            Some((id, text)) => {
                write_id(h, Some(*id));
                h.write_u32(text.len() as u32);
                for word in text.as_bytes().chunks(4) {
                    let mut bytes = [0; 4];
                    bytes[..word.len()].copy_from_slice(word);
                    h.write_u32(u32::from_le_bytes(bytes));
                }
            }
        }
    }
}

/// Builds the tree from the pre-tick state and applies the checked action. The usual call in `tick`:
/// `match ui_tick::<MyGame>(state, inputs, ctx, |s| &mut s.ui) { ... }`.
pub fn ui_tick<G: Game>(
    state: &mut G::State,
    inputs: &Inputs,
    ctx: &mut TickCtx,
    ui: impl FnOnce(&mut G::State) -> &mut UiState,
) -> Option<UiEvent> {
    let tree = UiTree::of::<G>(state);
    ui(state).apply(&tree, inputs.ui, ctx)
}
