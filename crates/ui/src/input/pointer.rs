//! The mouse (Fixed rule 10): a press on a target, or anywhere on the screen while a modal is open, is consumed
//! and its button bit cleared from the recorded mouse until release; a release over the pressed widget acts on
//! it, a release elsewhere does nothing.

use super::{Cx, on_screen};
use crate::layout::tab_at;
use fixed::Vec2Fx;
use game::mouse_buttons::{LEFT, MIDDLE, RIGHT};
use game::widget::Role;
use game::{UiAction, WidgetId};

/// A press being held on a widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Press {
    button: u8,
    target: WidgetId,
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

    pub fn resolve(&mut self, cx: &mut Cx, p: super::UiPointer, out: &mut Vec<UiAction>) {
        let down = p.buttons & !self.buttons;
        let up = self.buttons & !p.buttons;
        self.buttons = p.buttons;
        self.consumed &= !up;
        let at = p.pos.filter(|&pos| on_screen(pos));
        if let Some(press) = self.press.filter(|press| up & press.button != 0) {
            self.press = None;
            let over = at.and_then(|pos| cx.layout.hit(pos, false));
            if let (Some(pos), Some(hit)) = (at, over.filter(|h| h.id == press.target)) {
                out.extend(release(cx, hit.id, press.button, pos));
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
                self.press = Some(Press {
                    button: bit,
                    target: hit.id,
                });
            }
        }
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
