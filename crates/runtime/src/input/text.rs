//! Platform text reports translated into the shared, ordered text interface.

use winit::event::Ime;

use super::TextEvent;

/// One native text report after the platform event has been decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextReport {
    /// Text a physical key produced, before any IME commit that may repeat it.
    Key(String),
    /// Text the platform or IME commits to the focused field.
    Commit(String),
}

impl TextReport {
    /// Decode the winit events this lane translates today.
    pub fn from_ime(ime: &Ime) -> Option<Self> {
        match ime {
            Ime::Commit(text) => Some(Self::Commit(text.clone())),
            _ => None,
        }
    }
}

/// Translates native text reports into the shared text events.
///
/// Platform key text waits in a small buffer so an IME commit that repeats it becomes one event
/// instead of two. [`DesktopText::flush`] emits anything still waiting when the field loses
/// capture or the host finishes a frame.
#[derive(Clone, Debug, Default)]
pub struct DesktopText {
    pending: String,
}

impl DesktopText {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn translate(&mut self, report: TextReport, out: &mut Vec<TextEvent>) {
        match report {
            TextReport::Key(text) => self.pending.push_str(&text),
            TextReport::Commit(text) => {
                if text.is_empty() {
                    return;
                }
                if self.pending != text {
                    self.flush(out);
                }
                self.pending.clear();
                out.push(TextEvent::Commit(text));
            }
        }
    }

    /// Translate one winit IME report, ignoring lifecycle events this commit does not handle.
    pub fn translate_ime(&mut self, ime: &Ime, out: &mut Vec<TextEvent>) {
        if let Some(report) = TextReport::from_ime(ime) {
            self.translate(report, out);
        }
    }

    /// Emit platform key text that no IME commit repeated.
    pub fn flush(&mut self, out: &mut Vec<TextEvent>) {
        if !self.pending.is_empty() {
            out.push(TextEvent::Commit(std::mem::take(&mut self.pending)));
        }
    }
}
