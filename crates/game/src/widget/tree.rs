//! The tree a game's `ui` declares, and the engine-owned UI state the game keeps in its own state.

use super::{Node, Place, Role, TextRef, Widget};
use crate::{Game, WidgetId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Engine-owned UI state that a game keeps in its state and hashes: the focused widget, the slot picked up with
/// keys or a gamepad, and committed text still arriving in chunks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiState {
    pub(super) focus: Option<WidgetId>,
    pub(super) held: Option<WidgetId>,
    pub(super) text: Option<(WidgetId, String)>,
}

impl UiState {
    pub fn focus(&self) -> Option<WidgetId> {
        self.focus
    }
    pub fn held(&self) -> Option<WidgetId> {
        self.held
    }
}

/// The widgets declared for one state, in tree order, with the UI state they were declared against.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UiTree {
    widgets: Vec<Widget>,
    ids: BTreeMap<WidgetId, usize>,
    state: UiState,
    capture: bool,
}

impl UiTree {
    /// A fresh tree from `G::ui`.
    pub fn of<G: Game>(state: &G::State) -> UiTree {
        let mut tree = UiTree::default();
        G::ui(state, &mut tree);
        tree
    }

    /// Records the UI state the tree is declared against; call it first in `Game::ui`.
    pub fn begin(&mut self, state: &UiState) {
        self.state = state.clone();
    }

    /// A root panel.
    pub fn screen(&mut self, id: WidgetId, place: Place, f: impl FnOnce(&mut Node)) {
        self.root(Role::Screen, id, place, f);
    }

    /// A root panel that draws over everything else and takes the scope (Fixed rule 3).
    pub fn modal(&mut self, id: WidgetId, place: Place, f: impl FnOnce(&mut Node)) {
        self.root(Role::Modal, id, place, f);
    }

    fn root(&mut self, role: Role, id: WidgetId, place: Place, f: impl FnOnce(&mut Node)) {
        let mut w = Widget::new(role);
        w.id = Some(id);
        w.place = Some(place);
        let parent = self.push(None, 0, w);
        f(&mut Node {
            tree: self,
            parent,
            depth: 1,
        });
    }

    /// Whether directions, confirm and back drive the UI (Fixed rule 10).
    pub fn capture_navigation(&mut self, on: bool) {
        self.capture = on;
    }

    pub fn is_empty(&self) -> bool {
        self.widgets.is_empty()
    }

    /// Every widget, in tree order.
    pub fn widgets(&self) -> &[Widget] {
        &self.widgets
    }

    pub fn get(&self, id: WidgetId) -> Option<&Widget> {
        self.ids.get(&id).map(|&i| &self.widgets[i])
    }

    pub fn captures_navigation(&self) -> bool {
        self.capture
    }

    /// The tree index of `id`.
    pub fn index(&self, id: WidgetId) -> Option<usize> {
        self.ids.get(&id).copied()
    }

    /// Adds `w` under `parent` and returns its index.
    pub(super) fn push(
        &mut self,
        parent: Option<usize>,
        _depth: usize,
        mut w: Widget,
    ) -> Option<usize> {
        let index = self.widgets.len();
        w.parent = parent;
        if let Some(TextRef::Key { key, .. }) = &w.label {
            w.key = key;
        }
        if let Some(id) = w.id {
            self.ids.insert(id, index);
        }
        self.widgets.push(w);
        Some(index)
    }

    pub(super) fn widget_mut(&mut self, index: usize) -> &mut Widget {
        &mut self.widgets[index]
    }
}
