//! Translating semantic screen-reader actions into recorded `UiAction`s or presentation-only
//! scroll and tab-cursor updates.

use super::defaults::valid_range;
use super::{A11yAction, A11yNode};
use crate::layout::PX;
use crate::{Layout, UiView};
use game::widget::{Role, UiTree, Widget};
use game::{UiAction, UiDir, UiText, WidgetId};

/// Virtual pixels scrolled per `A11yAction::Scroll`, matching `NOTCH` in `input/present.rs`.
const SCROLL_NOTCH: i64 = 40;

/// Result of translating one `A11yAction` targeting a semantic node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TranslatedAction {
    /// No recorded input (pure presentation scroll, tab cursor move, or redundant focus echo).
    None,
    /// One non-text action for `Resolver::queue_a11y_action`.
    Single(UiAction),
    /// Atomic text replacement batch (`1..=7` `UiAction::Text` chunks) for `Resolver::queue_a11y_text`.
    Text {
        field: WidgetId,
        chunks: Vec<UiAction>,
        clear_pending: bool,
    },
}

fn is_enabled(tree: &UiTree, id: WidgetId) -> bool {
    let mut cur = tree.index(id);
    let widgets = tree.widgets();
    while let Some(idx) = cur {
        if !widgets[idx].enabled {
            return false;
        }
        cur = widgets[idx].parent;
    }
    tree.index(id).is_some()
}

/// Maps an `A11yAction` targeting `target` to a [`TranslatedAction`], updating `tab_focus` and `view` for
/// presentation-only tab focus and scrolling.
pub fn translate_action(
    tree: &UiTree,
    target: &A11yNode,
    action: &A11yAction,
    view: &mut UiView,
    layout: &Layout,
    pending_focus: Option<WidgetId>,
    tab_focus: &mut Option<(WidgetId, u16)>,
) -> TranslatedAction {
    translate_inner(tree, target, action, view, layout, pending_focus, tab_focus)
        .unwrap_or(TranslatedAction::None)
}

fn translate_inner(
    tree: &UiTree,
    target: &A11yNode,
    action: &A11yAction,
    view: &mut UiView,
    layout: &Layout,
    pending_focus: Option<WidgetId>,
    tab_focus: &mut Option<(WidgetId, u16)>,
) -> Option<TranslatedAction> {
    use TranslatedAction::Single;
    match action {
        A11yAction::Dismiss => return Some(Single(UiAction::Back)),
        A11yAction::Scroll(dir) => {
            scroll_ancestor(tree, layout, target.widget, *dir, view);
            return None;
        }
        A11yAction::ScrollIntoView => {
            let idx = tree.index(target.widget?)?;
            let now = |id| layout.scrolled(id).map_or(0, |s| s[1]);
            for (id, axis, offset) in crate::view::reveal_index(tree, layout, idx, now) {
                view.scroll_to(id, axis, offset);
            }
            return None;
        }
        _ => {}
    }
    let id = target.widget.filter(|&id| is_enabled(tree, id))?;
    let w = tree.get(id)?;
    let tab_set = |w: &Widget, idx: u16, tf: &mut Option<(WidgetId, u16)>| {
        if w.role != Role::Tabs || idx >= w.tabs {
            return None;
        }
        *tf = Some((id, idx));
        Some(Single(UiAction::Set(id, i32::from(idx))))
    };
    match action {
        A11yAction::Focus => {
            if let Some(idx) = target.tab_index {
                if w.role != Role::Tabs || idx >= w.tabs {
                    return None;
                }
                *tab_focus = Some((id, idx));
            }
            let current = pending_focus.or_else(|| tree.focus());
            (current != Some(id)).then_some(Single(UiAction::Focus(id)))
        }
        A11yAction::Activate => match target.tab_index {
            Some(idx) => tab_set(w, idx, tab_focus),
            None => matches!(
                w.role,
                Role::Button | Role::Toggle | Role::Slot | Role::TextField | Role::Element
            )
            .then_some(Single(UiAction::Activate(id))),
        },
        A11yAction::Alternate => (w.alternate
            && matches!(w.role, Role::Button | Role::Slot | Role::Element)
            && (w.role != Role::Slot || w.slot.is_some()))
        .then_some(Single(UiAction::Alternate(id))),
        A11yAction::Increment | A11yAction::Decrement => {
            let up = matches!(action, A11yAction::Increment);
            let step = |v: i32, d: i32| {
                if up {
                    v.saturating_add(d)
                } else {
                    v.saturating_sub(d)
                }
            };
            let next = match w.role {
                Role::Slider => step(w.value, valid_range(w.range)?.step.raw()),
                Role::Tabs if w.tabs > 0 => step(w.value, 1).clamp(0, i32::from(w.tabs) - 1),
                _ => return None,
            };
            Some(Single(UiAction::Set(id, next)))
        }
        A11yAction::SetValue(v) => match w.role {
            Role::Toggle => Some(Single(UiAction::Set(id, i32::from(*v != 0)))),
            Role::Slider if valid_range(w.range).is_some() => Some(Single(UiAction::Set(id, *v))),
            Role::Tabs if w.tabs > 0 => Some(Single(UiAction::Set(
                id,
                (*v).clamp(0, i32::from(w.tabs) - 1),
            ))),
            _ => None,
        },
        A11yAction::SelectTab(idx) => tab_set(w, *idx, tab_focus),
        A11yAction::SetText(s) if w.role == Role::TextField && w.max_bytes > 0 => {
            let mut end = s.len().min(usize::from(w.max_bytes));
            while !s.is_char_boundary(end) {
                end -= 1;
            }
            let raw: Vec<UiText> = UiText::chunks(&s[..end]).collect();
            let last = raw.len().saturating_sub(1);
            let chunks = raw
                .into_iter()
                .enumerate()
                .map(|(i, chunk)| UiAction::Text {
                    field: id,
                    chunk,
                    last: i == last,
                })
                .collect();
            Some(TranslatedAction::Text {
                field: id,
                chunks,
                clear_pending: tree.has_pending_text(id),
            })
        }
        _ => None,
    }
}

fn scroll_ancestor(
    tree: &UiTree,
    layout: &Layout,
    start: Option<WidgetId>,
    dir: UiDir,
    view: &mut UiView,
) {
    let (want_axis, sign) = match dir {
        UiDir::Left => (0usize, -1i64),
        UiDir::Right => (0usize, 1i64),
        UiDir::Up => (1usize, -1i64),
        UiDir::Down => (1usize, 1i64),
    };
    let mut cur = start.and_then(|id| tree.index(id));
    let widgets = tree.widgets();
    while let Some(idx) = cur {
        let w = &widgets[idx];
        if matches!(w.role, Role::Scroll | Role::List)
            && let Some((id, [axis, applied, max])) =
                w.id.and_then(|id| Some((id, layout.scrolled(id)?)))
            && axis as usize == want_axis
        {
            let next = (applied + sign * SCROLL_NOTCH * PX).clamp(0, max.max(0));
            if next != applied {
                view.scroll_to(id, want_axis, next);
            }
            return;
        }
        cur = w.parent;
    }
}
