//! Browser text field reports translated into the shared, ordered text interface.

use runtime::input::{Capture, DeviceEvent, HostEvent, KeyCode, TextEvent};

/// One report from the DOM text field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldReport {
    /// The field took keyboard focus from the canvas.
    Focus,
    /// The field lost focus and returns game play.
    Blur,
    /// A composition began.
    CompositionStart,
    /// The current composing string, after an update.
    CompositionUpdate(String),
    /// The final composing string, when the composition ended.
    CompositionEnd(String),
    /// Text inserted by the field outside a composition.
    Insert(String),
    /// The last character was deleted.
    Erase,
    /// Enter, which submits.
    Enter,
    /// Escape, which gives up the edit.
    Escape,
}

/// What the page's text field holds between two edits, so that the browser has something to delete and reports it: a
/// phone's keyboard sends no key for that.
pub const FIELD_FILL: &str = "\u{200b}";

/// The report of an `input` event of `kind` (its `inputType`), with the text it inserted, if it says so, and the
/// field's whole text after it. A composition reports itself.
pub fn input_report(kind: &str, data: Option<String>, value: &str) -> Option<FieldReport> {
    match kind {
        "insertCompositionText" | "deleteCompositionText" | "deleteByComposition" => None,
        "insertLineBreak" | "insertParagraph" => Some(FieldReport::Enter),
        kind if kind.starts_with("delete") => Some(FieldReport::Erase),
        // Pasted text is only in the field.
        _ => Some(FieldReport::Insert(
            data.unwrap_or_else(|| value.replace(FIELD_FILL, "")),
        )),
    }
}

/// Where the page's keyboard focus is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusAt {
    Canvas,
    Field,
    /// On nothing, while the page itself has it: a phone's keyboard was put away.
    Nowhere,
    /// On something else of the page, or in another window.
    Elsewhere,
}

/// What the player does about the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusMove {
    /// Focus the field, which brings up a phone's keyboard.
    ToField,
    ToCanvas,
    /// Submit the text and focus the canvas.
    Submit,
    /// The game lost the focus, as when the canvas does.
    Leave,
    /// The game has it again, in the field.
    Back,
}

/// How many frames the field may keep the focus before editing starts: a tap focuses it at once, and the game hears of
/// the tap in its next tick.
const FOCUS_FRAMES: u8 = 30;

/// Keeps the page's focus on the text field while the game edits text, and on the canvas otherwise.
#[derive(Clone, Copy, Debug, Default)]
pub struct FieldFocus {
    in_field: bool,
    edited: bool,
    submitted: bool,
    away: bool,
    frames: u8,
}

impl FieldFocus {
    /// One frame's move.
    pub fn step(&mut self, at: FocusAt, editing: bool) -> Option<FocusMove> {
        let was_in = std::mem::replace(&mut self.in_field, at == FocusAt::Field);
        let edited = std::mem::replace(&mut self.edited, editing);
        self.submitted &= editing;
        match at {
            FocusAt::Canvas => {
                (self.away, self.frames) = (false, 0);
                (editing && !self.submitted).then_some(FocusMove::ToField)
            }
            FocusAt::Field if self.away => {
                self.away = false;
                Some(FocusMove::Back)
            }
            FocusAt::Field => {
                self.frames = if editing {
                    0
                } else {
                    self.frames.saturating_add(1)
                };
                let done = !editing && (edited || self.frames > FOCUS_FRAMES);
                done.then_some(FocusMove::ToCanvas)
            }
            FocusAt::Nowhere if was_in && editing => {
                self.submitted = true;
                Some(FocusMove::Submit)
            }
            FocusAt::Nowhere if was_in => Some(FocusMove::ToCanvas),
            FocusAt::Elsewhere if was_in => {
                (self.away, self.frames) = (true, 0);
                Some(FocusMove::Leave)
            }
            _ => None,
        }
    }
}

/// Translates DOM field and composition reports into host events.
///
/// A composition emits preedit updates then clears the preedit before its commit. Browsers also
/// report the final composition text through an `input` event, so only the first insertion that
/// repeats a composition end is deduplicated.
#[derive(Clone, Debug, Default)]
pub struct FieldText {
    focused: bool,
    composing: Option<String>,
    dedup: Option<String>,
}

impl FieldText {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn has_focus(&self) -> bool {
        self.focused
    }

    pub fn is_composing(&self) -> bool {
        self.composing.is_some()
    }

    pub fn translate(&mut self, report: FieldReport, out: &mut Vec<HostEvent>) {
        match report {
            FieldReport::Focus => {
                self.dedup = None;
                if !self.focused {
                    self.focused = true;
                    out.push(HostEvent::Capture(Capture::TextField));
                }
            }
            FieldReport::Blur => {
                self.dedup = None;
                if self.focused {
                    self.focused = false;
                    self.clear_composition(out);
                    out.push(HostEvent::Capture(Capture::Play));
                }
            }
            FieldReport::CompositionStart => {
                self.dedup = None;
                if self.focused {
                    self.composing = Some(String::new());
                }
            }
            FieldReport::CompositionUpdate(text) => {
                self.dedup = None;
                if self.focused {
                    self.composing = Some(text.clone());
                    out.push(text_event(TextEvent::Preedit(text)));
                }
            }
            FieldReport::CompositionEnd(text) => {
                self.dedup = None;
                if self.focused {
                    self.clear_composition(out);
                    if !text.is_empty() {
                        self.dedup = Some(text.clone());
                        out.push(text_event(TextEvent::Commit(text)));
                    }
                }
            }
            FieldReport::Erase => self.press(KeyCode::Backspace, out),
            FieldReport::Enter => self.press(KeyCode::Enter, out),
            FieldReport::Escape => self.press(KeyCode::Escape, out),
            FieldReport::Insert(text) => {
                if self.focused && self.composing.is_none() && !text.is_empty() {
                    if self.dedup.as_deref() == Some(text.as_str()) {
                        self.dedup = None;
                    } else {
                        self.dedup = None;
                        out.push(text_event(TextEvent::Commit(text)));
                    }
                }
            }
        }
    }

    /// Presses a key and lets it go. In a composition the keys are the input method's.
    fn press(&mut self, key: KeyCode, out: &mut Vec<HostEvent>) {
        self.dedup = None;
        if self.focused && self.composing.is_none() {
            out.extend([true, false].map(|down| HostEvent::Device(DeviceEvent::Key(key, down))));
        }
    }

    fn clear_composition(&mut self, out: &mut Vec<HostEvent>) {
        if self.composing.take().is_some() {
            out.push(text_event(TextEvent::Preedit(String::new())));
        }
    }
}

fn text_event(event: TextEvent) -> HostEvent {
    HostEvent::Text(event)
}

#[cfg(target_arch = "wasm32")]
mod glue {
    use std::cell::RefCell;
    use std::rc::Rc;

    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};
    use web_sys::{CompositionEvent, Event, HtmlInputElement, InputEvent};

    use super::{FieldReport, FieldText};
    use runtime::input::HostEvent;

    /// The queue one attached field appends host events to.
    pub type FieldQueue = Rc<RefCell<Vec<HostEvent>>>;

    /// A DOM event name and the closure listening for it.
    type Listener = (&'static str, Closure<dyn FnMut(Event)>);

    /// Attaches composition, insertion, focus and blur listeners to one DOM field.
    ///
    /// The listeners stay attached while this value lives and are removed when it drops. A focus
    /// report activates text capture; a blur restores play capture after clearing the composition.
    pub struct FieldListeners {
        field: HtmlInputElement,
        state: Rc<RefCell<FieldText>>,
        queue: FieldQueue,
        callbacks: Vec<Listener>,
    }

    impl FieldListeners {
        pub fn attach(field: &HtmlInputElement, queue: FieldQueue) -> Result<Self, JsValue> {
            let mut listeners = Self {
                field: field.clone(),
                state: Rc::new(RefCell::new(FieldText::new())),
                queue,
                callbacks: Vec::new(),
            };
            listeners.add("focus", |_| Some(FieldReport::Focus))?;
            listeners.add("blur", |_| Some(FieldReport::Blur))?;
            listeners.add("compositionstart", |_| Some(FieldReport::CompositionStart))?;
            listeners.add("compositionupdate", |event| {
                event
                    .dyn_ref::<CompositionEvent>()
                    .map(|event| FieldReport::CompositionUpdate(event.data().unwrap_or_default()))
            })?;
            listeners.add("compositionend", |event| {
                event
                    .dyn_ref::<CompositionEvent>()
                    .map(|event| FieldReport::CompositionEnd(event.data().unwrap_or_default()))
            })?;
            listeners.add("input", |event| {
                let input = event.dyn_ref::<InputEvent>()?;
                if input.input_type() == "insertCompositionText" {
                    return None;
                }
                input.data().map(FieldReport::Insert)
            })?;
            Ok(listeners)
        }

        fn add<F>(&mut self, name: &'static str, report: F) -> Result<(), JsValue>
        where
            F: Fn(&Event) -> Option<FieldReport> + 'static,
        {
            let state = Rc::clone(&self.state);
            let queue = Rc::clone(&self.queue);
            let closure = Closure::new(move |event: Event| {
                let Some(report) = report(&event) else {
                    return;
                };
                let mut out = Vec::new();
                state.borrow_mut().translate(report, &mut out);
                if !out.is_empty() {
                    queue.borrow_mut().extend(out);
                }
            });
            self.field
                .add_event_listener_with_callback(name, closure.as_ref().unchecked_ref())?;
            self.callbacks.push((name, closure));
            Ok(())
        }
    }

    impl Drop for FieldListeners {
        fn drop(&mut self) {
            for (name, closure) in self.callbacks.drain(..) {
                let _ = self
                    .field
                    .remove_event_listener_with_callback(name, closure.as_ref().unchecked_ref());
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use glue::{FieldListeners, FieldQueue};
