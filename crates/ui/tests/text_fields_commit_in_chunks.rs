//! Conformance test 33 of the UI toolkit contract (Fixed rules 3, 5 and 12, and ruling 5 after U-0): activating a
//! text field starts editing in the host; IME composition and the edit buffer are presentation and never recorded;
//! submitting records the text, cut to the field's limit at a character boundary, as `Text` chunks of at most 23
//! bytes, one per tick (128 bytes take six); and while the field captures input, the physical keys it consumes
//! never become buttons or axes.

use fixed::Fx;
use game::buttons::{ACTION, BACK};
use game::session::Session;
use game::widget::{Anchor, Place, UiEvent, ui_tick};
use game::{
    ConfigError, DrawList, Game, Inputs, PlayerInput, StateHasher, TickCtx, UiAction, UiState,
    UiText, UiTree, View, WidgetId,
};
use serde::Serialize;
use ui::{Layout, Resolver, Strings, TextEvent, Theme, UiEnv, UiPointer, UiView, layout};

const FIELD: WidgetId = WidgetId::of("note.field", 0);
const OK: WidgetId = WidgetId::of("note.ok", 0);

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Note {
    ui: UiState,
    text: String,
    commits: u32,
}

struct Notes;

impl Game for Notes {
    type Config = ();
    type State = Note;
    const NAME: &'static str = "notes";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<Note, ConfigError> {
        Ok(Note {
            ui: UiState::default(),
            text: "draft".into(),
            commits: 0,
        })
    }

    fn tick(state: &mut Note, inputs: &Inputs, ctx: &mut TickCtx) {
        if let Some(UiEvent::TextCommitted { text, .. }) =
            ui_tick::<Notes>(state, inputs, ctx, |s| &mut s.ui)
        {
            state.text = text;
            state.commits += 1;
        }
    }

    fn hash(state: &Note, h: &mut StateHasher) {
        state.ui.hash_into(h);
        h.write_u32(state.text.len() as u32);
        state.text.bytes().for_each(|b| h.write_u32(u32::from(b)));
        h.write_u32(state.commits);
    }

    fn draw(_state: &Note, _out: &mut DrawList) {}

    fn view(_state: &Note) -> View {
        View {
            center: Default::default(),
            half_height: Fx::from_int(8),
        }
    }

    fn ui(state: &Note, ui: &mut UiTree) {
        ui.begin(&state.ui);
        ui.screen(
            WidgetId::of("note", 0),
            Place::screen(Anchor::Center),
            |n| {
                n.column(|n| {
                    n.text_field(FIELD, &state.text, 128);
                    n.button(OK, "OK");
                });
            },
        );
        ui.capture_navigation(true);
    }
}

struct Host {
    session: Session<Notes>,
    resolver: Resolver,
    view: UiView,
}

impl Host {
    fn new() -> Host {
        Host {
            session: Session::new((), 1, 16).unwrap(),
            resolver: Resolver::new(),
            view: UiView::new(),
        }
    }

    fn laid(&self) -> (UiTree, Layout) {
        let tree = UiTree::of::<Notes>(self.session.state());
        let env = UiEnv::headless();
        let strings = Strings::new(None, &env.locale);
        let (laid, _) = layout(&tree, &Theme::default(), &env, &strings, &self.view, None);
        (tree, laid)
    }

    /// One tick with player one's `buttons` and `axis` and these text events; the recorded input.
    fn tick(&mut self, buttons: u16, axis: [i8; 2], text: &[TextEvent]) -> Inputs {
        let (tree, laid) = self.laid();
        let mut inputs = Inputs::default();
        inputs.players[0] = PlayerInput { axis, buttons };
        let env = UiEnv::headless();
        self.resolver.resolve(
            &tree,
            &laid,
            &env,
            &mut self.view,
            UiPointer::default(),
            &[],
            text,
            &mut inputs,
        );
        self.session.step(&inputs);
        *self.session.record().inputs.last().unwrap()
    }

    fn idle(&mut self) -> Inputs {
        self.tick(0, [0, 0], &[])
    }

    /// Focus the field and start editing with confirm.
    fn edit(&mut self) {
        let got = self.tick(ACTION, [0, 0], &[]);
        assert_eq!(got.ui, Some(UiAction::Activate(FIELD)));
        self.idle();
    }
}

fn commit(s: &str) -> TextEvent {
    TextEvent::Commit(s.into())
}

#[test]
fn composition_is_shown_and_never_recorded() {
    let mut host = Host::new();
    host.edit();
    assert_eq!(host.view.edit(), Some((FIELD, "draft", "")));
    let before = host.session.state().clone();
    let shown = [
        host.tick(0, [0, 0], &[TextEvent::Preedit("ka".into())]),
        host.tick(0, [0, 0], &[TextEvent::Preedit("かな".into())]),
    ];
    assert!(shown.iter().all(|i| *i == Inputs::default()));
    assert_eq!(host.view.edit(), Some((FIELD, "draft", "かな")));
    host.tick(0, [0, 0], &[commit("仮名"), TextEvent::Erase, commit("!")]);
    assert_eq!(host.view.edit(), Some((FIELD, "draft仮!", "")));
    assert_eq!(host.session.state(), &before, "nothing reached the state");
}

#[test]
fn a_submit_records_the_text_in_chunks_one_per_tick() {
    let mut host = Host::new();
    host.edit();
    let long = "abcdefghijklmnopqrstuvw".repeat(6);
    assert_eq!(long.len(), 138);
    let first = host.tick(
        0,
        [0, 0],
        &[TextEvent::Erase, commit(&long), TextEvent::Submit],
    );
    let mut chunks = vec![first.ui];
    while let Some(action) = host.idle().ui {
        chunks.push(Some(action));
    }
    let want: Vec<_> = UiText::chunks(&("draf".to_string() + &long)[..128])
        .collect::<Vec<_>>()
        .into_iter()
        .enumerate()
        .map(|(i, chunk)| {
            Some(UiAction::Text {
                field: FIELD,
                chunk,
                last: i == 5,
            })
        })
        .collect();
    assert_eq!(want.len(), 6, "128 bytes take six chunks");
    assert_eq!(chunks, want);
    let state = host.session.state();
    assert_eq!((state.text.len(), state.commits), (128, 1));
    assert_eq!(host.view.edit(), None, "editing ended");
}

#[test]
fn the_limit_cuts_at_a_character_boundary() {
    let mut host = Host::new();
    host.edit();
    // "draft" is 5 bytes; 41 three-byte characters make 128, and the 42nd would cross the limit.
    let wide = "語".repeat(42);
    host.tick(0, [0, 0], &[commit(&wide)]);
    assert_eq!(host.view.edit().map(|e| e.1.len()), Some(5 + 41 * 3));
    host.tick(0, [0, 0], &[TextEvent::Submit]);
    while host.idle().ui.is_some() {}
    let text = &host.session.state().text;
    assert_eq!(text.len(), 128);
    assert!(text.ends_with('語'));
}

#[test]
fn keys_the_field_consumes_never_become_buttons_or_axes() {
    let mut host = Host::new();
    host.edit();
    let typed = [
        host.tick(ACTION | BACK, [1, -1], &[commit("a")]),
        host.tick(ACTION, [0, 1], &[]),
        host.tick(0, [-1, 0], &[commit("b")]),
    ];
    for got in typed {
        assert_eq!(got.players[0], PlayerInput::default());
        assert_eq!(got.ui, None);
    }
    assert_eq!(host.session.state().ui.focus(), Some(FIELD));
    // Submitting with confirm still held: leaving the field needs a fresh press.
    host.tick(ACTION, [0, 0], &[TextEvent::Submit]);
    while host.tick(ACTION, [0, 0], &[]).ui.is_some() {}
    assert_eq!(host.session.state().text, "draftab");
    let held = host.tick(ACTION, [0, 0], &[]);
    assert_eq!((held.ui, held.players[0].buttons), (None, 0));
    let fresh = [host.idle(), host.tick(0, [0, -1], &[])];
    assert_eq!(fresh[1].ui, Some(UiAction::Focus(OK)));
}

#[test]
fn cancel_drops_the_edit_and_text_outside_a_field_is_ignored() {
    let mut host = Host::new();
    let ignored = host.tick(0, [0, 0], &[commit("x"), TextEvent::Submit]);
    assert_eq!(ignored.ui, None);
    assert_eq!(host.view.edit(), None);
    host.edit();
    host.tick(0, [0, 0], &[commit("zzz"), TextEvent::Cancel]);
    assert_eq!(host.view.edit(), None);
    assert_eq!(host.idle().ui, None);
    assert_eq!(host.session.state().text, "draft");
    assert_eq!(
        host.tick(0, [0, -1], &[]).ui,
        Some(UiAction::Focus(OK)),
        "navigation is back"
    );
}
