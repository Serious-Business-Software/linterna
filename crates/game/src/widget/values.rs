//! Declared values checked against their rules.

use super::{Role, Widget};
use crate::prelude::*;

/// Puts `w`'s declared values inside their rules and names each field that was outside one.
pub(super) fn bad_values(w: &mut Widget) -> Vec<&'static str> {
    let mut bad = Vec::new();
    match w.role {
        Role::Slider => match w.range {
            Some(r) if r.step.raw() <= 0 || r.min > r.max => bad.push("range"),
            Some(r) if w.value < r.min.raw() || w.value > r.max.raw() => bad.push("value"),
            _ => {}
        },
        Role::Tabs if w.value >= i32::from(w.tabs) => {
            w.value = i32::from(w.tabs.saturating_sub(1));
            bad.push("value");
        }
        Role::TextField => {
            if !(1..=128).contains(&w.max_bytes) {
                w.max_bytes = w.max_bytes.clamp(1, 128);
                bad.push("max_bytes");
            }
            if w.text
                .as_ref()
                .is_some_and(|t| t.len() > usize::from(w.max_bytes))
            {
                bad.push("text");
            }
        }
        _ => {}
    }
    bad
}
