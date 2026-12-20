//! Stable text for a layout: `Layout::describe` for tests and tools, `describe_ui` for the agent's widget query.

use super::{Layout, UiRect};
use crate::Strings;
use game::WidgetId;
use game::widget::{Role, UiTree};
use std::collections::BTreeMap;
use std::fmt::Write;

fn rect(r: UiRect) -> String {
    let [x, y, w, h] = r.to_px();
    format!("{x},{y} {w}x{h}")
}

/// A raw `Fx` value as a short decimal.
fn decimal(raw: i32) -> String {
    format!("{}", f64::from(raw) / 65536.0)
}

fn meets(a: UiRect, b: UiRect) -> bool {
    let ([ax, ay, aw, ah], [bx, by, bw, bh]) = (a.to_px(), b.to_px());
    ax < bx + bw && bx < ax + aw && ay < by + bh && by < ay + ah
}

impl Layout {
    /// One line per widget in tree order: index, id, rectangle, then any clip, scroll content size and text
    /// (size, lines, and the number of runs for rich text).
    pub fn describe(&self) -> String {
        let names: BTreeMap<usize, WidgetId> = self.ids.iter().map(|(&id, &i)| (i, id)).collect();
        let mut out = String::new();
        for (i, &r) in self.rects.iter().enumerate() {
            let _ = write!(out, "{i}");
            if let Some(id) = names.get(&i) {
                let _ = write!(out, " #{:08x}", id.0);
            }
            let _ = write!(out, " {}", rect(r));
            if let Some(c) = self.clip(i) {
                let _ = write!(out, " clip={}", rect(c));
            }
            if let Some([w, h]) = names.get(&i).and_then(|&id| self.content_size(id)) {
                let _ = write!(out, " content={}x{}", w.0 >> 16, h.0 >> 16);
            }
            if let Some(t) = self.text(i) {
                let _ = write!(out, " {}px {:?}", t.px, t.lines);
                if !t.runs.is_empty() {
                    let _ = write!(out, " runs={}", t.runs.len());
                }
            }
            out.push('\n');
        }
        out
    }
}

/// The agent's view of the UI: one line per widget in tree order, indented by depth, with its role, id,
/// rectangle, the text it shows, its value and flags: `focused` and `held` from the tree's repaired state, and
/// `hidden` for a widget scrolled out of its viewport.
pub fn describe_ui(tree: &UiTree, layout: &Layout, strings: &Strings) -> String {
    let (focus, held) = (tree.focus(), tree.held());
    let mut out = String::new();
    let mut depth = Vec::with_capacity(tree.widgets().len());
    for (i, w) in tree.widgets().iter().enumerate() {
        let d = w.parent.map_or(0, |p| depth[p] + 1);
        depth.push(d);
        let _ = write!(out, "{:width$}{}", "", w.role.name(), width = d * 2);
        if let Some(id) = w.id {
            let _ = write!(out, " #{:08x}", id.0);
        }
        let r = layout.rect_at(i);
        let _ = write!(out, " {}", rect(r));
        if let Some(t) = layout.text(i) {
            let sep = if w.role == Role::Tabs { " | " } else { " " };
            let _ = write!(out, " {:?}", t.lines.join(sep));
        } else if w.role == Role::Element
            && let Some(l) = &w.label
        {
            let _ = write!(out, " {:?}", strings.text(l));
        }
        let value = match w.role {
            Role::Toggle => Some(if w.value != 0 { "on" } else { "off" }.to_string()),
            Role::Tabs => Some(w.value.to_string()),
            Role::Progress => Some(decimal(w.value)),
            Role::Slider => w.range.map(|g| {
                let (min, max) = (decimal(g.min.raw()), decimal(g.max.raw()));
                format!("{} in {min}..{max}", decimal(w.value))
            }),
            Role::Slot => Some(w.slot.map_or("empty".to_string(), |c| {
                format!("{}/{} x{}", c.sprite.name(), c.frame, c.count)
            })),
            _ => None,
        };
        if let Some(v) = value {
            let _ = write!(out, " ={v}");
        }
        if let Some(tip) = &w.tooltip {
            let _ = write!(out, " tip={:?}", strings.text(tip));
        }
        let hidden = layout.clip(i).is_some_and(|c| !meets(r, c));
        let flags = [
            (w.id.is_some() && w.id == focus, "focused"),
            (w.id.is_some() && w.id == held, "held"),
            (!w.enabled, "disabled"),
            (w.selected, "selected"),
            (hidden, "hidden"),
        ];
        for (on, flag) in flags {
            if on {
                let _ = write!(out, " {flag}");
            }
        }
        out.push('\n');
    }
    out
}
