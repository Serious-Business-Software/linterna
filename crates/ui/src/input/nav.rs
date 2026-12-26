//! Keyboard and gamepad navigation (Fixed rules 10 and 11): player one's axis edges, with repeats while held,
//! become `Focus` on the widget the fixed directional search reaches.

use super::Resolver;
use crate::{Layout, UiEnv};
use game::widget::{Role, UiTree, Widget};
use game::{Inputs, PlayerInput, UiAction, UiDir, WidgetId};

/// Ticks a direction is held before it repeats, then ticks between repeats.
pub const REPEAT_AFTER: u32 = 18;
pub const REPEAT_EVERY: u32 = 6;

/// The last tick's axis signs and how long each has been held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Repeat {
    axis: [i8; 2],
    held: [u32; 2],
}

impl Repeat {
    /// The directions that fire this tick for `axis` (x positive right, y positive up), x first.
    pub fn fire(&mut self, axis: [i8; 2]) -> Vec<UiDir> {
        let mut out = Vec::new();
        for (a, &value) in axis.iter().enumerate() {
            let v = value.signum();
            let fire = if v == 0 || v != self.axis[a] {
                self.held[a] = 0;
                v != 0
            } else {
                self.held[a] += 1;
                let h = self.held[a];
                h >= REPEAT_AFTER && (h - REPEAT_AFTER).is_multiple_of(REPEAT_EVERY)
            };
            self.axis[a] = v;
            if fire {
                out.push(match (a, v > 0) {
                    (0, true) => UiDir::Right,
                    (0, false) => UiDir::Left,
                    (_, true) => UiDir::Up,
                    (_, false) => UiDir::Down,
                });
            }
        }
        out
    }
}

/// A direction on the screen, y down.
fn unit(dir: UiDir) -> [i64; 2] {
    match dir {
        UiDir::Up => [0, -1],
        UiDir::Down => [0, 1],
        UiDir::Left => [-1, 0],
        UiDir::Right => [1, 0],
    }
}

fn centre(layout: &Layout, id: WidgetId) -> Option<[i64; 2]> {
    let r = layout.rect(id)?;
    let [x, y, w, h] = [r.x, r.y, r.w, r.h].map(|v| i64::from(v.raw()));
    Some([x + w / 2, y + h / 2])
}

/// The lowest `d + 2 * |sideways|` among `order` from `c` towards `dir`, ties by focus order.
fn best(
    layout: &Layout,
    order: &[WidgetId],
    from: WidgetId,
    c: [i64; 2],
    dir: UiDir,
    within: impl Fn(WidgetId) -> bool,
) -> Option<WidgetId> {
    let u = unit(dir);
    order
        .iter()
        .filter(|&&id| id != from && within(id))
        .filter_map(|&id| {
            let p = centre(layout, id)?;
            let (dx, dy) = (p[0] - c[0], p[1] - c[1]);
            let d = dx * u[0] + dy * u[1];
            let side = (dx * u[1] - dy * u[0]).abs();
            (d > 0).then_some((d + 2 * side, id))
        })
        .enumerate()
        .min_by_key(|&(k, (score, _))| (score, k))
        .map(|(_, (_, id))| id)
}

/// Where a direction from `focus` lands by Fixed rule 11: the `nav` override, the best candidate, or the best
/// from the opposite edge of the nearest `wrap` ancestor. With no focus, the first of the focus order.
pub(crate) fn search(
    tree: &UiTree,
    layout: &Layout,
    focus: Option<WidgetId>,
    dir: UiDir,
) -> Option<WidgetId> {
    let order = tree.focus_order();
    let Some(from) = focus.filter(|f| order.contains(f)) else {
        return order.first().copied();
    };
    let w = tree.get(from)?;
    if let Some(to) = w.nav[dir as usize].filter(|t| order.contains(t)) {
        return Some(to);
    }
    let c = centre(layout, from)?;
    if let Some(to) = best(layout, &order, from, c, dir, |_| true) {
        return Some(to);
    }
    let widgets = tree.widgets();
    let mut at = tree.index(from)?;
    while let Some(p) = widgets[at].parent {
        at = p;
        if !widgets[p].wrap {
            continue;
        }
        let r = layout.rect_at(p);
        let [x, y, w, h] = [r.x, r.y, r.w, r.h].map(|v| i64::from(v.raw()));
        let start = match dir {
            UiDir::Down => [c[0], y],
            UiDir::Up => [c[0], y + h],
            UiDir::Right => [x, c[1]],
            UiDir::Left => [x + w, c[1]],
        };
        let inside = |id: WidgetId| {
            let mut i = tree.index(id);
            while let Some(k) = i {
                if k == p {
                    return true;
                }
                i = widgets[k].parent;
            }
            false
        };
        return best(layout, &order, from, start, dir, inside);
    }
    None
}

/// The tab a press of left or right picks on the tabs widget `focus`, whose value is `now`: `None` for any other widget
/// or direction, past either end, and where the game set the direction's own target.
pub(super) fn turn(tree: &UiTree, focus: WidgetId, now: i32, dir: UiDir) -> Option<UiAction> {
    let step = match dir {
        UiDir::Left => -1,
        UiDir::Right => 1,
        UiDir::Up | UiDir::Down => return None,
    };
    let own = |w: &&Widget| w.role == Role::Tabs && w.nav[dir as usize].is_none();
    tree.get(focus).filter(own)?;
    set_tab(tree, focus, now, step)
}

/// `Set` of the tab `step` on from `now`, when that is another tab.
fn set_tab(tree: &UiTree, id: WidgetId, now: i32, step: i32) -> Option<UiAction> {
    match tree.check(UiAction::Set(id, now + step)).ok()? {
        UiAction::Set(_, v) if v != now => Some(UiAction::Set(id, v)),
        _ => None,
    }
}

impl Resolver {
    /// Takes in player one's buttons and axes and keeps the buttons the UI has taken from `inputs`. Returns the
    /// buttons that went down and the directions that fire.
    pub(super) fn follow(&mut self, inputs: &mut Inputs) -> (u16, Vec<UiDir>) {
        let p = &mut inputs.players[0];
        let pressed = p.buttons & !self.buttons;
        self.buttons = p.buttons;
        self.taken &= p.buttons;
        p.buttons &= !self.taken;
        (pressed, self.repeat.fire(p.axis))
    }

    /// Player one's directions, confirm, back and tab bits drive the UI when the tree captures navigation, and
    /// are then cleared from the recorded input (Fixed rule 10), the buttons until they are let go.
    pub(super) fn keys(
        &mut self,
        tree: &UiTree,
        layout: &Layout,
        env: &UiEnv,
        inputs: &mut Inputs,
    ) {
        let (pressed, dirs) = self.follow(inputs);
        if !tree.captures_navigation() || self.editing.is_some() {
            return;
        }
        let c = env.controls;
        let mut focus = self.focus(tree);
        for dir in dirs {
            let tab = focus.and_then(|at| turn(tree, at, self.value(tree, at), dir));
            if let Some(set) = tab {
                self.push(set);
                continue;
            }
            let to = search(tree, layout, focus, dir);
            if let Some(to) = to.filter(|&to| Some(to) != focus) {
                focus = Some(to);
                self.push(UiAction::Focus(to));
            }
        }
        if pressed & c.confirm != 0
            && let Some(a) = focus.and_then(|f| tree.check(UiAction::Activate(f)).ok())
        {
            self.push(a);
        }
        if pressed & c.back != 0 {
            self.push(UiAction::Back);
        }
        for (bits, step) in [(c.next_tab, 1), (c.prev_tab, -1)] {
            if let Some(a) = (pressed & bits != 0)
                .then(|| self.tab(tree, step))
                .flatten()
            {
                self.push(a);
            }
        }
        let used = c.confirm | c.back | c.next_tab | c.prev_tab;
        self.taken |= self.buttons & used;
        inputs.players[0] = PlayerInput {
            axis: [0, 0],
            buttons: self.buttons & !self.taken,
        };
    }

    /// `Set` on the first tabs widget in scope, `step` tabs on from its value after the queued actions; `None`
    /// when that does not change it.
    fn tab(&self, tree: &UiTree, step: i32) -> Option<UiAction> {
        let w = tree.widgets().iter().find(|w| {
            w.role == Role::Tabs
                && w.id
                    .is_some_and(|id| tree.check(UiAction::Focus(id)).is_ok())
        })?;
        let id = w.id?;
        set_tab(tree, id, self.value(tree, id), step)
    }

    /// The value of the widget `id` after the queued actions.
    fn value(&self, tree: &UiTree, id: WidgetId) -> i32 {
        let queued = self.queue.iter().rev().find_map(|a| match *a {
            UiAction::Set(to, v) if to == id => Some(v),
            _ => None,
        });
        queued.unwrap_or_else(|| tree.get(id).map_or(0, |w| w.value))
    }
}
