//! The tree a game's `ui` declares, and the engine-owned UI state the game keeps in its own state.

use super::{Node, Place, Role, TextRef, Widget};
use crate::prelude::*;
use crate::{Game, WidgetId};
use alloc::collections::{BTreeMap, BTreeSet};
use serde::{Deserialize, Serialize};

/// Widgets per tree; later ones are left out with one [`TreeWarning::TooMany`].
pub const MAX_WIDGETS: usize = 4096;
/// Nesting levels per tree, a root panel being the first; deeper widgets are left out with one
/// [`TreeWarning::TooDeep`].
pub const MAX_DEPTH: usize = 32;

/// A mistake in a declared tree. Each is reported once per id, or once per tree for the limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeWarning {
    /// A second widget with this id; it and its children were left out.
    DuplicateId {
        id: WidgetId,
        key: &'static str,
    },
    TooMany,
    TooDeep,
    /// A declared value outside its rule: `range`, `value`, `max_bytes` or `text`.
    BadValue {
        id: WidgetId,
        field: &'static str,
    },
}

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
    pub(super) state: UiState,
    capture: bool,
    warnings: Vec<TreeWarning>,
    warned: BTreeSet<WidgetId>,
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
        if let Some(parent) = self.push(None, 0, w) {
            f(&mut Node {
                tree: self,
                parent,
                depth: 1,
            });
        }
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

    /// Named widgets in ascending ID order, independent of layout order.
    pub fn widget_ids(&self) -> impl ExactSizeIterator<Item = WidgetId> + '_ {
        self.ids.keys().copied()
    }

    pub fn get(&self, id: WidgetId) -> Option<&Widget> {
        self.ids.get(&id).map(|&i| &self.widgets[i])
    }

    /// The texts only a service knows ([`TextRef::Service`]) that widgets show as labels: their keys and ids.
    pub fn service_texts(&self) -> impl Iterator<Item = (&'static str, u32)> + '_ {
        self.widgets.iter().filter_map(|w| match w.label {
            Some(TextRef::Service { key, id, .. }) => Some((key, id)),
            _ => None,
        })
    }

    pub fn captures_navigation(&self) -> bool {
        self.capture
    }

    /// The tree index of `id`.
    pub fn index(&self, id: WidgetId) -> Option<usize> {
        self.ids.get(&id).copied()
    }

    /// Whether `UiState::text` currently holds uncommitted chunks for `field`.
    pub fn has_pending_text(&self, field: WidgetId) -> bool {
        matches!(&self.state.text, Some((id, _)) if *id == field)
    }

    /// One line per widget in tree order: its role, id, text and whatever differs from a new widget. Stable text.
    pub fn describe(&self) -> String {
        super::describe::describe(self)
    }

    /// Every warning of the declaration, in the order found.
    pub fn warnings(&self) -> &[TreeWarning] {
        &self.warnings
    }

    fn warn_once(&mut self, warning: TreeWarning) {
        if !self.warnings.contains(&warning) {
            self.warnings.push(warning);
        }
    }

    /// Adds `w` under `parent` at nesting `depth` (0 for a root) and returns its index, or `None` when Fixed rule 4
    /// leaves it out.
    pub(super) fn push(
        &mut self,
        parent: Option<usize>,
        depth: usize,
        mut w: Widget,
    ) -> Option<usize> {
        let index = self.widgets.len();
        if index >= MAX_WIDGETS {
            self.warn_once(TreeWarning::TooMany);
            return None;
        }
        if depth >= MAX_DEPTH {
            self.warn_once(TreeWarning::TooDeep);
            return None;
        }
        if let Some(id) = w.id.filter(|id| self.ids.contains_key(id)) {
            let key = match &w.label {
                Some(TextRef::Key { key, .. }) => key,
                _ => "",
            };
            if self.warned.insert(id) {
                self.warnings.push(TreeWarning::DuplicateId { id, key });
            }
            return None;
        }
        if let Some(id) = w.id {
            for field in super::values::bad_values(&mut w) {
                self.warnings.push(TreeWarning::BadValue { id, field });
            }
        }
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
