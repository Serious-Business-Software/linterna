//! Scope, focus order and the check every recorded UI action passes before a tick (Fixed rules 3, 6 and 7).

use super::{Role, UiTree, Widget};
use crate::prelude::*;
use crate::{UiAction, WidgetId};

/// Why a UI action was dropped before the tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rejection {
    NoTree,
    Unknown,
    Disabled,
    OutOfScope,
    WrongRole,
    BadValue,
    SameSlot,
    Empty,
    NotAccepted,
}

fn focusable(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::Toggle
            | Role::Slider
            | Role::Tabs
            | Role::Slot
            | Role::TextField
            | Role::Element
    )
}

impl UiTree {
    fn scope_index(&self) -> Option<usize> {
        self.widgets().iter().rposition(|w| w.role == Role::Modal)
    }

    /// The last declared modal, which holds the scope; `None` when the whole tree is in scope.
    pub fn scope(&self) -> Option<WidgetId> {
        self.scope_index().and_then(|i| self.widgets()[i].id)
    }

    /// The widget at `index` and each of its ancestors, nearest first.
    fn chain(&self, index: usize) -> impl Iterator<Item = &Widget> + '_ {
        let mut at = Some(index);
        core::iter::from_fn(move || {
            let w = &self.widgets()[at?];
            at = w.parent;
            Some(w)
        })
    }

    fn enabled_at(&self, index: usize) -> bool {
        self.chain(index).all(|w| w.enabled)
    }

    fn in_scope(&self, index: usize) -> bool {
        match self.scope_index() {
            None => true,
            Some(root) => core::iter::successors(Some(index), |&i| self.widgets()[i].parent)
                .any(|i| i == root),
        }
    }

    /// Focusable widgets in scope that are enabled, by `order` (unset counts as `u16::MAX`), then tree order.
    pub fn focus_order(&self) -> Vec<WidgetId> {
        let mut found: Vec<(u16, usize, WidgetId)> = (0..self.widgets().len())
            .filter(|&i| focusable(self.widgets()[i].role))
            .filter(|&i| self.enabled_at(i) && self.in_scope(i))
            .filter_map(|i| {
                let w = &self.widgets()[i];
                Some((w.order.unwrap_or(u16::MAX), i, w.id?))
            })
            .collect();
        found.sort_unstable();
        found.into_iter().map(|(_, _, id)| id).collect()
    }

    /// The declared state's focus, repaired by Fixed rule 6.
    pub fn focus(&self) -> Option<WidgetId> {
        self.repair_focus(self.state.focus)
    }

    /// `focus` if it is still focusable in scope, else the first of the focus order when the tree captures
    /// navigation or a modal is open, else `None`.
    pub(super) fn repair_focus(&self, focus: Option<WidgetId>) -> Option<WidgetId> {
        let order = self.focus_order();
        match focus {
            Some(id) if order.contains(&id) => Some(id),
            _ if self.captures_navigation() || self.scope().is_some() => order.first().copied(),
            _ => None,
        }
    }

    /// The declared state's held slot, cleared when it no longer names a filled slot.
    pub fn held(&self) -> Option<WidgetId> {
        self.repair_held(self.state.held)
    }

    pub(super) fn repair_held(&self, held: Option<WidgetId>) -> Option<WidgetId> {
        let id = held?;
        self.get(id)
            .filter(|w| w.role == Role::Slot && w.slot.is_some())
            .map(|_| id)
    }

    /// The widget `id` names, if an action may reach it: in the tree, enabled with its containers, in scope.
    fn target(&self, id: WidgetId) -> Result<&Widget, Rejection> {
        let index = self.index(id).ok_or(Rejection::Unknown)?;
        if !self.enabled_at(index) {
            return Err(Rejection::Disabled);
        }
        if !self.in_scope(index) {
            return Err(Rejection::OutOfScope);
        }
        Ok(&self.widgets()[index])
    }

    fn slot(&self, id: WidgetId) -> Result<&Widget, Rejection> {
        let w = self.target(id)?;
        if w.role == Role::Slot {
            Ok(w)
        } else {
            Err(Rejection::WrongRole)
        }
    }

    /// The action as it is recorded, or why it is dropped (Fixed rule 3).
    pub fn check(&self, action: UiAction) -> Result<UiAction, Rejection> {
        if self.is_empty() {
            return Err(Rejection::NoTree);
        }
        let wrong = Err(Rejection::WrongRole);
        match action {
            UiAction::Back => Ok(action),
            UiAction::Focus(id) => {
                let w = self.target(id)?;
                if focusable(w.role) { Ok(action) } else { wrong }
            }
            UiAction::Activate(id) => match self.target(id)?.role {
                Role::Button | Role::Toggle | Role::Slot | Role::TextField | Role::Element => {
                    Ok(action)
                }
                _ => wrong,
            },
            UiAction::Alternate(id) => {
                let w = self.target(id)?;
                let takes =
                    matches!(w.role, Role::Button | Role::Slot | Role::Element) && w.alternate;
                if takes { Ok(action) } else { wrong }
            }
            UiAction::Set(id, v) => {
                let w = self.target(id)?;
                canonical(w, v).map(|v| UiAction::Set(id, v))
            }
            UiAction::Move { from, to } => {
                if from == to {
                    return Err(Rejection::SameSlot);
                }
                let (source, target) = (self.slot(from)?, self.slot(to)?);
                let content = source.slot.ok_or(Rejection::Empty)?;
                if target.accepts & content.tags == 0 {
                    return Err(Rejection::NotAccepted);
                }
                Ok(action)
            }
            UiAction::Text { field, .. } => {
                let w = self.target(field)?;
                if w.role != Role::TextField {
                    return wrong;
                }
                let pending = match &self.state.text {
                    Some((id, text)) if *id == field => text.len(),
                    _ => 0,
                };
                if pending >= usize::from(w.max_bytes) {
                    return Err(Rejection::BadValue);
                }
                Ok(action)
            }
        }
    }
}

/// A `Set` value made canonical for its widget: toggles 0 or 1, sliders clamped and snapped to a step, tabs clamped.
fn canonical(w: &Widget, v: i32) -> Result<i32, Rejection> {
    match w.role {
        Role::Toggle => Ok(i32::from(v != 0)),
        Role::Tabs if w.tabs == 0 => Err(Rejection::BadValue),
        Role::Tabs => Ok(v.clamp(0, i32::from(w.tabs) - 1)),
        Role::Slider => {
            let r = w.range.ok_or(Rejection::BadValue)?;
            let (min, max, step) = (
                i64::from(r.min.raw()),
                i64::from(r.max.raw()),
                i64::from(r.step.raw()),
            );
            if step <= 0 || min > max {
                return Err(Rejection::BadValue);
            }
            let offset = i64::from(v).clamp(min, max) - min;
            let mut snapped = min + (2 * offset + step) / (2 * step) * step;
            if snapped > max {
                snapped -= step;
            }
            Ok(snapped as i32)
        }
        _ => Err(Rejection::WrongRole),
    }
}
