//! Platform text reports translated into the shared, ordered text interface.

use winit::event::Ime;

use super::TextEvent;

/// One native text report after the platform event has been decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextReport {
    /// The IME became available for the focused field.
    Enabled,
    /// A composing string; an empty string clears the composition.
    Preedit(String),
    /// Text the platform or IME commits to the focused field.
    Commit(String),
    /// The IME went away from the focused field.
    Disabled,
    /// Text a physical key produced, before any IME commit that may repeat it.
    Key(String),
}

impl TextReport {
    /// Decode one winit IME event. The cursor position is for the host widget and is not recorded.
    pub fn from_ime(ime: &Ime) -> Self {
        match ime {
            Ime::Enabled => Self::Enabled,
            Ime::Preedit(text, _) => Self::Preedit(text.clone()),
            Ime::Commit(text) => Self::Commit(text.clone()),
            Ime::Disabled => Self::Disabled,
        }
    }
}

/// Translates native text reports into the shared text events.
///
/// Platform key text waits in a small buffer so an IME commit that repeats it becomes one event
/// instead of two. Key text is dropped while a preedit is active because the IME commits that
/// composition itself. [`DesktopText::flush`] emits anything still waiting when the field loses
/// capture or the host finishes a frame.
#[derive(Clone, Debug, Default)]
pub struct DesktopText {
    pending: String,
    preedit: Option<String>,
}

impl DesktopText {
    pub fn new() -> Self {
        Self::default()
    }

    /// True while a non-empty preedit owns the composition.
    pub fn is_composing(&self) -> bool {
        self.preedit.is_some()
    }

    pub fn translate(&mut self, report: TextReport, out: &mut Vec<TextEvent>) {
        match report {
            TextReport::Key(text) => {
                if self.preedit.is_none() {
                    self.pending.push_str(&text);
                }
            }
            TextReport::Enabled => self.flush(out),
            TextReport::Preedit(text) => {
                self.flush(out);
                if text.is_empty() {
                    self.clear_preedit(out);
                } else {
                    self.preedit = Some(text.clone());
                    out.push(TextEvent::Preedit(text));
                }
            }
            TextReport::Commit(text) => {
                self.clear_preedit(out);
                if text.is_empty() {
                    return;
                }
                if self.pending != text {
                    self.flush(out);
                }
                self.pending.clear();
                out.push(TextEvent::Commit(text));
            }
            TextReport::Disabled => {
                self.flush(out);
                self.clear_preedit(out);
            }
        }
    }

    /// Translate one winit IME report.
    pub fn translate_ime(&mut self, ime: &Ime, out: &mut Vec<TextEvent>) {
        self.translate(TextReport::from_ime(ime), out);
    }

    /// Emit platform key text that no IME commit repeated.
    pub fn flush(&mut self, out: &mut Vec<TextEvent>) {
        if !self.pending.is_empty() {
            out.push(TextEvent::Commit(std::mem::take(&mut self.pending)));
        }
    }

    fn clear_preedit(&mut self, out: &mut Vec<TextEvent>) {
        if self.preedit.take().is_some() {
            out.push(TextEvent::Preedit(String::new()));
        }
    }
}
