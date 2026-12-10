//! Text fields (Fixed rules 3, 5 and 12, and ruling 5 after U-0): activating a field starts editing in the host,
//! from the field's value. Composition and the edit buffer live in the `UiView` and are never recorded; a submit
//! records the buffer, cut to the field's limit at a character boundary, as `Text` chunks, in order. While a field
//! is edited it captures the keyboard, so player one's buttons and axes are cleared from the recorded input.

use super::{Resolver, TextEvent};
use crate::UiView;
use game::widget::{Role, UiTree};
use game::{UiAction, UiText};

/// `s` cut to at most `max` bytes, at a character boundary.
fn cut(s: &mut String, max: usize) {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s.truncate(end);
}

impl Resolver {
    /// Starts editing when an activation of a text field is queued, and routes this tick's text to the field
    /// being edited. Returns whether a field captured the keyboard this tick.
    pub(super) fn text(&mut self, tree: &UiTree, view: &mut UiView, events: &[TextEvent]) -> bool {
        if self.editing.is_none() {
            let activated = self.queue.iter().find_map(|a| match *a {
                UiAction::Activate(id) => tree.get(id).filter(|w| w.role == Role::TextField),
                _ => None,
            });
            if let Some(w) = activated {
                self.editing = w.id;
                let value = w.text.clone().unwrap_or_default();
                view.edit = w.id.map(|id| (id, value, String::new()));
            }
        }
        let Some(field) = self.editing else {
            return false;
        };
        let reachable = tree.check(UiAction::Focus(field)).is_ok();
        let (Some(w), true, Some((_, mut buffer, mut preedit))) =
            (tree.get(field), reachable, view.edit.take())
        else {
            self.editing = None;
            return false;
        };
        let max = usize::from(w.max_bytes);
        for event in events {
            match event {
                TextEvent::Preedit(s) => preedit = s.clone(),
                TextEvent::Commit(s) => {
                    preedit.clear();
                    buffer.push_str(s);
                    cut(&mut buffer, max);
                }
                TextEvent::Erase => {
                    buffer.pop();
                }
                TextEvent::Submit => {
                    let chunks: Vec<UiText> = UiText::chunks(&buffer).collect();
                    let last = chunks.len().saturating_sub(1);
                    for (i, chunk) in chunks.into_iter().enumerate() {
                        self.push(UiAction::Text {
                            field,
                            chunk,
                            last: i == last,
                        });
                    }
                    self.editing = None;
                    return true;
                }
                TextEvent::Cancel => {
                    self.editing = None;
                    return true;
                }
            }
        }
        view.edit = Some((field, buffer, preedit));
        true
    }
}
