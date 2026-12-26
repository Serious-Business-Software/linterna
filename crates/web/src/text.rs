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

/// Whether a finger that lifts at `at`, from the top left of a canvas of `css` page pixels that draws `drawable` pixels,
/// is on one of the text fields' `areas` ([`RunnerUi::text_areas`](runtime::runner_ui::RunnerUi::text_areas)).
pub fn on_text_area(at: [f64; 2], css: [f64; 2], drawable: [u32; 2], areas: &[[f32; 4]]) -> bool {
    let [x, y] = [0, 1].map(|i| (at[i] * f64::from(drawable[i]) / css[i]) as f32);
    let on = |[left, top, right, bottom]: &[f32; 4]| {
        (*left..*right).contains(&x) && (*top..*bottom).contains(&y)
    };
    areas.iter().any(on)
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
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};
    use web_sys::{
        CompositionEvent, Event, FocusOptions, HtmlCanvasElement, HtmlInputElement, InputEvent,
        KeyboardEvent, TouchEvent,
    };

    use super::{FIELD_FILL, FieldReport, FieldText, FocusAt, input_report, on_text_area};
    use runtime::input::HostEvent;

    /// The queue one attached field appends host events to.
    pub type FieldQueue = Rc<RefCell<Vec<HostEvent>>>;

    /// A DOM event name and the closure listening for it.
    type Listener = (&'static str, Closure<dyn FnMut(Event)>);

    /// The id of a page's own field, used in place of one made here.
    const TEXT_FIELD_ID: &str = "linterna-text";

    /// How the field looks: it is there for the browser and its keyboards only. iOS zooms in on text under 16 px.
    const FIELD_STYLE: &str = "position:fixed;left:0;top:0;width:1px;height:1px;margin:0;padding:0;border:0;\
        outline:0;opacity:0;font-size:16px;pointer-events:none;";

    /// The page's own field, or a new one beside `canvas`, where a page in full screen still has it.
    fn find_or_make(canvas: &HtmlCanvasElement) -> Result<(HtmlInputElement, bool), JsValue> {
        let document = canvas.owner_document().ok_or("no document")?;
        let own = document.get_element_by_id(TEXT_FIELD_ID);
        if let Some(field) = own.and_then(|e| e.dyn_into::<HtmlInputElement>().ok()) {
            return Ok((field, false));
        }
        let field: HtmlInputElement = document.create_element("input")?.dyn_into()?;
        for (name, value) in [
            ("type", "text"),
            ("tabindex", "-1"),
            ("aria-hidden", "true"),
            ("autocomplete", "off"),
            ("autocapitalize", "off"),
            ("autocorrect", "off"),
            ("spellcheck", "false"),
            ("enterkeyhint", "done"),
            ("style", FIELD_STYLE),
        ] {
            field.set_attribute(name, value)?;
        }
        let parent = canvas
            .parent_element()
            .ok_or("the canvas is not on the page")?;
        parent.append_child(&field)?;
        Ok((field, true))
    }

    /// Attaches composition, insertion, focus and blur listeners to one DOM field.
    ///
    /// The listeners stay attached while this value lives and are removed when it drops, with a field made for them. A focus
    /// report activates text capture; a blur restores play capture after clearing the composition.
    pub struct FieldListeners {
        field: HtmlInputElement,
        state: Rc<RefCell<FieldText>>,
        queue: FieldQueue,
        callbacks: Vec<Listener>,
        canvas: HtmlCanvasElement,
        /// The field was made here, and goes with this value.
        made: bool,
        /// The focus is on its way to the field: the canvas has lost it and the field has not heard yet.
        taking: Rc<Cell<bool>>,
        /// Where the text fields are on the drawable.
        areas: Rc<RefCell<Vec<[f32; 4]>>>,
        on_touch: Option<Closure<dyn FnMut(TouchEvent)>>,
    }

    impl FieldListeners {
        pub fn attach(canvas: &HtmlCanvasElement, queue: FieldQueue) -> Result<Self, JsValue> {
            let (field, made) = find_or_make(canvas)?;
            field.set_value(FIELD_FILL);
            let mut listeners = Self {
                field,
                canvas: canvas.clone(),
                made,
                taking: Rc::default(),
                areas: Rc::default(),
                on_touch: None,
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
                let value = field_of(event).map(|f| f.value()).unwrap_or_default();
                input_report(&input.input_type(), input.data(), &value)
            })?;
            listeners.add("keydown", |event| {
                let key = event.dyn_ref::<KeyboardEvent>()?;
                if let Some(field) = field_of(event).filter(|_| !key.is_composing()) {
                    caret_to_end(&field);
                }
                let report = match key.key().as_str() {
                    _ if key.is_composing() => return None,
                    "Enter" => Some(FieldReport::Enter),
                    "Escape" => Some(FieldReport::Escape),
                    // Tab would take the focus from the game.
                    "Tab" => None,
                    _ => return None,
                };
                event.prevent_default();
                report
            })?;
            listeners.listen_to_touches()?;
            Ok(listeners)
        }

        /// iOS brings up its keyboard only for a focus taken while it reports a touch, and the game hears of the tap in
        /// a later frame. So a finger that lifts on a text field focuses the page's at once, and [`FieldFocus`](super::FieldFocus)
        /// gives the focus back when no edit follows.
        fn listen_to_touches(&mut self) -> Result<(), JsValue> {
            let (field, canvas) = (self.field.clone(), self.canvas.clone());
            let (taking, areas) = (Rc::clone(&self.taking), Rc::clone(&self.areas));
            let closure = Closure::<dyn FnMut(TouchEvent)>::new(move |event: TouchEvent| {
                let rect = canvas.get_bounding_client_rect();
                let on_field = event.changed_touches().get(0).is_some_and(|touch| {
                    let [x, y] = [touch.client_x(), touch.client_y()].map(f64::from);
                    let at = [x - rect.left(), y - rect.top()];
                    let css = [rect.width(), rect.height()];
                    on_text_area(at, css, [canvas.width(), canvas.height()], &areas.borrow())
                });
                if on_field && !crate::screen_reader_on() {
                    // The mouse events that would follow would focus the canvas.
                    event.prevent_default();
                    focus_field(&field, &taking);
                }
            });
            let listener = closure.as_ref().unchecked_ref();
            self.canvas
                .add_event_listener_with_callback("touchend", listener)?;
            self.on_touch = Some(closure);
            Ok(())
        }

        /// Where the text fields are now, in drawable pixels.
        pub fn set_areas(&self, areas: Vec<[f32; 4]>) {
            *self.areas.borrow_mut() = areas;
        }

        /// Whether the field has the page's focus or is getting it.
        pub fn is_focused(&self) -> bool {
            self.taking.get() || self.state.borrow().has_focus()
        }

        /// Where the focus is, with `canvas` for whether the canvas has it.
        pub fn focus_at(&self, canvas: bool) -> FocusAt {
            let document = self.canvas.owner_document();
            let nothing = |d: &web_sys::Document| {
                let body = d.body().map(web_sys::Element::from);
                d.has_focus() == Ok(true)
                    && (d.active_element().is_none() || d.active_element() == body)
            };
            match () {
                _ if self.is_focused() => FocusAt::Field,
                _ if canvas => FocusAt::Canvas,
                _ if document.as_ref().is_some_and(nothing) => FocusAt::Nowhere,
                _ => FocusAt::Elsewhere,
            }
        }

        /// Moves the focus to the field, without scrolling the page.
        pub fn take_focus(&self) {
            focus_field(&self.field, &self.taking);
        }

        /// Gives the focus back to the canvas.
        pub fn give_focus(&self) {
            let options = FocusOptions::new();
            options.set_prevent_scroll(true);
            let _ = self.canvas.focus_with_options(&options);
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
                let mut state = state.borrow_mut();
                state.translate(report, &mut out);
                // A new value would end a composition.
                if !state.is_composing()
                    && let Some(field) = field_of(&event)
                    && field.value() != FIELD_FILL
                {
                    field.set_value(FIELD_FILL);
                }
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

    fn focus_field(field: &HtmlInputElement, taking: &Cell<bool>) {
        taking.set(true);
        let options = FocusOptions::new();
        options.set_prevent_scroll(true);
        let _ = field.focus_with_options(&options);
        taking.set(false);
    }

    /// Puts the caret after everything in the field. Left or Home moves it in front of [`FIELD_FILL`], where Backspace
    /// would delete nothing and the browser would report nothing.
    fn caret_to_end(field: &HtmlInputElement) {
        let end = field.value().encode_utf16().count() as u32;
        if field.selection_start() != Ok(Some(end)) {
            let _ = field.set_selection_range(end, end);
        }
    }

    fn field_of(event: &Event) -> Option<HtmlInputElement> {
        event.target()?.dyn_into().ok()
    }

    impl Drop for FieldListeners {
        fn drop(&mut self) {
            for (name, closure) in self.callbacks.drain(..) {
                let _ = self
                    .field
                    .remove_event_listener_with_callback(name, closure.as_ref().unchecked_ref());
            }
            if let Some(closure) = self.on_touch.take() {
                let listener = closure.as_ref().unchecked_ref();
                let _ = (self.canvas).remove_event_listener_with_callback("touchend", listener);
            }
            if self.made {
                self.field.remove();
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use glue::{FieldListeners, FieldQueue};
