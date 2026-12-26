//! Typing in the browser without help from the page (HG-4): what the player's own text field reports, typed into a
//! game's field, and where the page's focus goes while it is edited.

use game::widget::{Anchor, Place};
use game::{
    ConfigError, Game, Inputs, PlayerInput, StateHasher, TickCtx, UiAction, UiTree, WidgetId,
    buttons,
};
use runtime::input::{DeviceEvent, HostEvent, KeyCode};
use runtime::runner_ui::RunnerUi;
use web::text::{FIELD_FILL, FieldFocus, FieldReport, FieldText, FocusAt, FocusMove, input_report};

const NAME: WidgetId = WidgetId::of("name", 0);

struct Form;

impl Game for Form {
    type Config = ();
    type State = ();
    const NAME: &'static str = "Form";
    const TICK_RATE: u32 = 60;
    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
    fn ui(_: &(), ui: &mut UiTree) {
        ui.modal(
            WidgetId::of("form", 0),
            Place::screen(Anchor::Center),
            |n| {
                n.text_field(NAME, "", 12);
            },
        );
        ui.capture_navigation(true);
    }
}

/// The form with its field being edited, and what the page's field told the player so far.
struct Typing {
    ui: RunnerUi,
    field: FieldText,
}

impl Typing {
    fn new() -> Typing {
        let env = ui::UiEnv::headless();
        let host = ui::Host::new(ui::Theme::default(), None, env, 60);
        let mut typing = Typing {
            ui: RunnerUi::new(host, [1280, 720]),
            field: FieldText::new(),
        };
        typing.tick(buttons::ACTION, &[]);
        assert!(typing.ui.host().editing());
        typing.tick(0, &[FieldReport::Focus]);
        typing
    }

    /// One tick with these buttons held after these reports.
    fn tick(&mut self, buttons: u16, reports: &[FieldReport]) -> Inputs {
        let mut events = Vec::new();
        for report in reports {
            self.field.translate(report.clone(), &mut events);
        }
        self.ui.ingest(&events, [1280, 720]);
        let mut inputs = Inputs::default();
        inputs.players[0] = PlayerInput {
            axis: [0, 0],
            buttons,
        };
        self.ui.tick::<Form>(&(), &mut inputs);
        inputs
    }

    fn typed(&mut self, text: &str) -> FieldReport {
        input_report("insertText", Some(text.into()), "").expect("typing")
    }
}

#[test]
fn a_name_is_typed_corrected_and_submitted() {
    let mut typing = Typing::new();
    let erase = input_report("deleteContentBackward", None, "").unwrap();
    let reports = [
        typing.typed("A"),
        typing.typed("x"),
        erase,
        typing.typed("da"),
    ];
    assert_eq!(typing.tick(0, &reports).ui, None);
    let sent = typing.tick(buttons::START, &[FieldReport::Enter]);
    let Some(UiAction::Text { field, chunk, last }) = sent.ui else {
        panic!("{:?}", sent.ui);
    };
    assert_eq!((field, chunk.as_str(), last), (NAME, "Ada", true));
    assert_eq!(sent.players[0].buttons, 0);
    assert!(!typing.ui.host().editing());
}

#[test]
fn escape_gives_up_the_edit_and_no_menu_hears_of_it() {
    let mut typing = Typing::new();
    let first = typing.typed("A");
    typing.tick(0, &[first]);
    let gone = typing.tick(buttons::BACK, &[FieldReport::Escape]);
    assert_eq!((gone.ui, gone.players[0].buttons), (None, 0));
    assert!(!typing.ui.host().editing());
    assert_eq!(typing.tick(buttons::BACK, &[]).ui, None, "still held");
}

#[test]
fn an_input_event_says_what_it_did() {
    let typed = |text: &str| Some(FieldReport::Insert(text.into()));
    assert_eq!(
        input_report("insertText", Some("a".into()), "a"),
        typed("a")
    );
    let pasted = format!("{FIELD_FILL}two words");
    assert_eq!(
        input_report("insertFromPaste", None, &pasted),
        typed("two words")
    );
    let erase = Some(FieldReport::Erase);
    assert_eq!(input_report("deleteContentBackward", None, ""), erase);
    assert_eq!(
        input_report("insertLineBreak", None, ""),
        Some(FieldReport::Enter)
    );
    for kind in ["insertCompositionText", "deleteCompositionText"] {
        assert_eq!(input_report(kind, Some("a".into()), "a"), None);
    }
}

#[test]
fn keys_in_a_composition_are_the_input_methods() {
    let mut field = FieldText::new();
    let mut out = Vec::new();
    field.translate(FieldReport::Focus, &mut out);
    field.translate(FieldReport::CompositionStart, &mut out);
    out.clear();
    field.translate(FieldReport::Erase, &mut out);
    assert_eq!(out, []);
    field.translate(FieldReport::CompositionEnd(String::new()), &mut out);
    out.clear();
    field.translate(FieldReport::Erase, &mut out);
    let key = |down| HostEvent::Device(DeviceEvent::Key(KeyCode::Backspace, down));
    assert_eq!(out, [key(true), key(false)]);
}

#[test]
fn the_focus_follows_the_edit() {
    let mut focus = FieldFocus::default();
    assert_eq!(focus.step(FocusAt::Canvas, false), None);
    assert_eq!(focus.step(FocusAt::Canvas, true), Some(FocusMove::ToField));
    assert_eq!(focus.step(FocusAt::Field, true), None);
    // A click on the canvas takes the focus, and the edit goes on.
    assert_eq!(focus.step(FocusAt::Canvas, true), Some(FocusMove::ToField));
    assert_eq!(focus.step(FocusAt::Field, true), None);
    assert_eq!(focus.step(FocusAt::Field, false), Some(FocusMove::ToCanvas));
    assert_eq!(focus.step(FocusAt::Canvas, false), None);
}

#[test]
fn a_field_focused_for_nothing_gives_the_focus_back_after_a_while() {
    let mut focus = FieldFocus::default();
    let moves: Vec<_> = (0..400)
        .map(|_| focus.step(FocusAt::Field, false))
        .collect();
    assert_eq!(moves[..20], [None; 20]);
    // A canvas that cannot take the focus is asked again every frame, however long that goes on.
    assert_eq!(moves[39..], [Some(FocusMove::ToCanvas); 361]);
}

#[test]
fn putting_the_keyboard_away_submits_and_leaving_the_page_pauses() {
    let mut focus = FieldFocus::default();
    focus.step(FocusAt::Field, true);
    assert_eq!(focus.step(FocusAt::Nowhere, true), Some(FocusMove::Submit));
    // The submit is on its way: the field must not take the focus again.
    assert_eq!(focus.step(FocusAt::Canvas, true), None);
    assert_eq!(focus.step(FocusAt::Canvas, false), None);
    assert_eq!(focus.step(FocusAt::Canvas, true), Some(FocusMove::ToField));
    focus.step(FocusAt::Field, true);
    assert_eq!(focus.step(FocusAt::Elsewhere, true), Some(FocusMove::Leave));
    assert_eq!(focus.step(FocusAt::Elsewhere, false), None);
    assert_eq!(focus.step(FocusAt::Field, false), Some(FocusMove::Back));
}
