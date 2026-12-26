//! The mouse (Fixed rule 10): a press on a target, or anywhere on the screen while a modal is open, is consumed
//! and its button bit cleared from the recorded mouse until release; a release over the pressed widget acts on
//! it, a release elsewhere does nothing. Dragging a slider sets it; dragging a filled slot past 6 virtual pixels
//! shows its ghost and drops it on release.

use super::touch::{drop_at, far};
use super::{Cx, UiCue};
use crate::UiView;
use crate::layout::{slider_at, tab_at};
use fixed::Vec2Fx;
use game::mouse_buttons::{LEFT, MIDDLE, RIGHT};
use game::widget::Role;
use game::{UiAction, WidgetId};

/// A press being held on a widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Press {
    button: u8,
    target: WidgetId,
    origin: Vec2Fx,
    dragging: bool,
    /// The slider value last set by this press.
    value: Option<i32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Mouse {
    buttons: u8,
    consumed: u8,
    press: Option<Press>,
}

impl Mouse {
    /// The button bits the UI has taken until their release.
    pub fn consumed(&self) -> u8 {
        self.consumed
    }

    /// A tick with no widgets on the screen: a press on one is over, and `buttons` are held.
    pub fn idle(&mut self, buttons: u8) {
        self.buttons = buttons;
        self.consumed &= buttons;
        self.press = None;
    }

    /// The widget a held press is on while the pointer is over it, unless it is being dragged.
    pub fn pressing(&self, cx: &Cx, p: super::UiPointer) -> Option<WidgetId> {
        let press = self.press.filter(|press| !press.dragging)?;
        let over = p.pos.filter(|&pos| cx.layout.on_screen(pos))?;
        (cx.layout.hit(over, false)?.id == press.target).then_some(press.target)
    }

    pub fn resolve(
        &mut self,
        cx: &mut Cx,
        view: &mut UiView,
        p: super::UiPointer,
        out: &mut Vec<UiAction>,
    ) {
        let down = p.buttons & !self.buttons;
        let up = self.buttons & !p.buttons;
        self.buttons = p.buttons;
        self.consumed &= !up;
        let at = p.pos.filter(|&pos| cx.layout.on_screen(pos));
        if let (Some(press), Some(pos)) = (self.press.as_mut(), p.pos) {
            held(cx, view, press, pos, out);
        }
        if let Some(press) = self.press.filter(|press| up & press.button != 0) {
            self.press = None;
            if press.dragging {
                view.drag = None;
                let dropped = p.pos.and_then(|pos| drop_at(cx, press.target, pos, false));
                if p.pos.is_none() {
                    cx.cues.push(UiCue::DropRejected(press.target));
                }
                out.extend(dropped);
            } else {
                let over = at.and_then(|pos| cx.layout.hit(pos, false));
                if let (Some(pos), Some(hit)) = (at, over.filter(|h| h.id == press.target)) {
                    out.extend(release(cx, hit.id, press.button, pos));
                }
            }
        }
        for bit in [LEFT, RIGHT, MIDDLE] {
            if down & bit == 0 {
                continue;
            }
            let Some(pos) = at else { continue };
            let hit = cx.layout.hit(pos, false);
            if hit.is_some() || cx.tree.scope().is_some() {
                self.consumed |= bit;
            }
            if let (None, Some(hit), true) = (self.press, hit, bit != MIDDLE) {
                let mut press = Press {
                    button: bit,
                    target: hit.id,
                    origin: pos,
                    dragging: false,
                    value: None,
                };
                held(cx, view, &mut press, pos, out);
                self.press = Some(press);
            }
        }
    }
}

/// A held left press at `pos`: a slider takes the value under it when that changes; a filled slot moved more than
/// 6 virtual pixels starts a drag, and the ghost follows.
fn held(cx: &mut Cx, view: &mut UiView, press: &mut Press, pos: Vec2Fx, out: &mut Vec<UiAction>) {
    let Some(w) = cx.tree.get(press.target).filter(|_| press.button == LEFT) else {
        return;
    };
    if w.role == Role::Slider {
        if let Some(v) = slider_at(cx.tree, cx.layout, press.target, pos) {
            if v != press.value.unwrap_or(w.value) {
                out.push(UiAction::Set(press.target, v));
            }
            press.value = Some(v);
        }
    } else if press.dragging {
        view.drag = Some((press.target, pos));
    } else if w.role == Role::Slot && w.slot.is_some() && far(press.origin, pos, 6) {
        press.dragging = true;
        view.drag = Some((press.target, pos));
        cx.cues.push(UiCue::DragStart(press.target));
    }
}

/// What releasing `button` over `id` does: activate, the alternate action, or pick the tab under `pos`.
pub(crate) fn release(cx: &Cx, id: WidgetId, button: u8, pos: Vec2Fx) -> Option<UiAction> {
    let w = cx.tree.get(id)?;
    let action = match (w.role, button) {
        (Role::Tabs, LEFT) => {
            let tab = tab_at(cx.tree, cx.layout, id, pos)?;
            if tab == w.value {
                return None;
            }
            UiAction::Set(id, tab)
        }
        (Role::Slider, _) => return None,
        (_, LEFT) => UiAction::Activate(id),
        (_, RIGHT) if w.alternate => UiAction::Alternate(id),
        _ => return None,
    };
    cx.tree.check(action).ok()
}
