//! Touch (Fixed rule 10): a tap is a contact that ends over the widget it started on, by touch areas, without
//! moving more than 8 virtual pixels; a contact held still for 300 ms shows the widget's tooltip and, on a filled
//! slot, starts a drag that gives one `Move` when lifted over another slot. Only the first contact counts.

use super::pointer::release;
use super::{Cx, TouchPhase, UiCue, UiTouch};
use crate::UiView;
use crate::layout::slider_at;
use fixed::Vec2Fx;
use game::mouse_buttons::LEFT;
use game::widget::Role;
use game::{UiAction, WidgetId};

/// How far a contact may move, in virtual pixels, and still be a tap or a hold.
const SLOP: i64 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Contact {
    id: u64,
    origin: Vec2Fx,
    pos: Vec2Fx,
    target: Option<WidgetId>,
    /// The slider value last set by this contact.
    value: Option<i32>,
    ticks: u32,
    moved: bool,
    held: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Touch {
    contact: Option<Contact>,
}

/// Whether `b` is more than `px` virtual pixels from `a`.
pub(crate) fn far(a: Vec2Fx, b: Vec2Fx, px: i64) -> bool {
    let dx = i64::from(b.x.raw()) - i64::from(a.x.raw());
    let dy = i64::from(b.y.raw()) - i64::from(a.y.raw());
    dx * dx + dy * dy > (px << 16) * (px << 16)
}

/// The widget under `p`, by touch areas for a touch, on the virtual screen only.
fn under(cx: &Cx, p: Vec2Fx, touch: bool) -> Option<WidgetId> {
    cx.layout
        .on_screen(p)
        .then(|| cx.layout.hit(p, touch))
        .flatten()
        .map(|h| h.id)
}

/// The `Move` a drag from `from` lifted at `p` gives, if the slot there takes it; a refused drop cues.
pub(crate) fn drop_at(cx: &mut Cx, from: WidgetId, p: Vec2Fx, touch: bool) -> Option<UiAction> {
    let to = under(cx, p, touch).filter(|&to| to != from);
    let action = to.and_then(|to| cx.tree.check(UiAction::Move { from, to }).ok());
    if action.is_none() {
        cx.cues.push(UiCue::DropRejected(from));
    }
    action
}

impl Touch {
    /// The widget the contact is on, until it moves, is held or ends.
    pub fn pressing(&self) -> Option<WidgetId> {
        self.contact
            .filter(|c| !c.moved && !c.held)
            .and_then(|c| c.target)
    }

    /// This tick's contact events, then the hold after `hold` ticks.
    pub fn resolve(
        &mut self,
        cx: &mut Cx,
        view: &mut UiView,
        hold: u32,
        touches: &[UiTouch],
        out: &mut Vec<UiAction>,
    ) {
        if let Some(c) = self.contact.as_mut() {
            c.ticks += 1;
        }
        for t in touches {
            match (t.phase, self.contact) {
                (TouchPhase::Start, None) => {
                    self.contact = Some(Contact {
                        id: t.id,
                        origin: t.pos,
                        target: under(cx, t.pos, true),
                        pos: t.pos,
                        value: None,
                        ticks: 0,
                        moved: false,
                        held: false,
                    });
                }
                (_, Some(c)) if c.id != t.id => {}
                (TouchPhase::Move, Some(mut c)) => {
                    c.pos = t.pos;
                    c.moved |= !c.held && far(c.origin, t.pos, SLOP);
                    if let Some(drag) = view.drag.as_mut() {
                        drag.1 = t.pos;
                    }
                    self.contact = Some(c);
                }
                (TouchPhase::End, Some(mut c)) => {
                    c.pos = t.pos;
                    slide(cx, &mut c, out);
                    self.contact = None;
                    out.extend(lift(cx, view, c, t.pos));
                }
                (TouchPhase::Cancel, Some(_)) => {
                    self.contact = None;
                    view.tooltip = None;
                    view.drag = None;
                }
                _ => {}
            }
        }
        let Some(c) = self.contact.as_mut() else {
            return;
        };
        slide(cx, c, out);
        if c.held || c.moved || c.ticks < hold {
            return;
        }
        c.held = true;
        let Some(w) = c.target.and_then(|id| cx.tree.get(id)) else {
            return;
        };
        if w.tooltip.is_some() {
            view.tooltip = c.target;
        }
        if let (Role::Slot, Some(_), Some(id)) = (w.role, w.slot, c.target) {
            view.drag = Some((id, c.origin));
            cx.cues.push(UiCue::DragStart(id));
        }
    }
}

fn lift(cx: &mut Cx, view: &mut UiView, c: Contact, p: Vec2Fx) -> Option<UiAction> {
    view.tooltip = None;
    if let Some((from, _)) = view.drag.take() {
        return drop_at(cx, from, p, true);
    }
    let id = c
        .target
        .filter(|_| !c.held && !c.moved && !far(c.origin, p, SLOP))?;
    if under(cx, p, true) != Some(id) {
        return None;
    }
    release(cx, id, LEFT, p)
}

/// A contact on a slider sets the value under it when that changes, at most once per tick.
fn slide(cx: &Cx, c: &mut Contact, out: &mut Vec<UiAction>) {
    let Some(w) = c.target.and_then(|id| cx.tree.get(id)) else {
        return;
    };
    let id = c.target.filter(|_| w.role == Role::Slider);
    if let Some(v) = id.and_then(|id| slider_at(cx.tree, cx.layout, id, c.pos)) {
        if v != c.value.unwrap_or(w.value) {
            out.push(UiAction::Set(w.id.unwrap_or_default(), v));
        }
        c.value = Some(v);
    }
}
