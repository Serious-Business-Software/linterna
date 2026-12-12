//! QW-3: typewriter text counted in sim ticks, and a dialogue box declared with existing widgets.

use fixed::{Fx, WorldPos};
use game::dialogue::{BODY_LINES, BODY_MIN_HEIGHT, Typewriter, dialogue_box};
use game::session::Session;
use game::widget::{Anchor, Place, Role, Size};
use game::{
    ConfigError, DrawList, Game, HashState, Inputs, StateHasher, TickCtx, UiState, UiTree, View,
    WidgetId,
};

#[test]
fn characters_show_at_their_rate_in_ticks() {
    let mut t = Typewriter::new(20);
    let line = "Hello there, traveller.";
    let at = |t: &Typewriter| t.shown(line, 60);
    assert_eq!(at(&t), 0);
    for _ in 0..3 {
        t.advance();
    }
    assert_eq!(at(&t), 1, "20 a second is one every 3 ticks at 60 Hz");
    for _ in 3..30 {
        t.advance();
    }
    assert_eq!(at(&t), 10);
    assert_eq!(t.visible(line, 60), "Hello ther");
    assert!(!t.done(line, 60));
    for _ in 30..69 {
        t.advance();
    }
    assert_eq!(at(&t), 23);
    assert!(t.done(line, 60));
    assert_eq!(t.visible(line, 60), line);
}

#[test]
fn skip_zero_rates_and_long_waits_show_everything() {
    let line = "Wait.";
    let mut t = Typewriter::new(10);
    assert_eq!(t.visible(line, 60), "");
    t.skip();
    assert!(t.done(line, 60));
    t.restart();
    assert_eq!((t.shown(line, 60), t.cps, t.skipped), (0, 10, false));
    assert!(
        Typewriter::new(0).done(line, 60),
        "0 cps shows the line at once"
    );
    assert!(
        Typewriter::new(10).done(line, 0),
        "a zero tick rate shows the line at once"
    );
    let long = Typewriter {
        elapsed: u32::MAX,
        cps: u16::MAX,
        skipped: false,
    };
    assert_eq!(long.shown(line, 1), 5);
    let mut end = long;
    end.advance();
    assert_eq!(end.elapsed, u32::MAX, "advance saturates");
    assert!(Typewriter::new(5).done("", 60), "an empty line is done");
}

#[test]
fn lines_are_cut_on_characters_not_bytes() {
    let line = "¡Olé, café 日本!";
    let mut t = Typewriter::new(60);
    for n in 0..=line.chars().count() {
        let shown = t.visible(line, 60);
        assert_eq!(shown.chars().count(), n);
        assert!(line.starts_with(shown));
        t.advance();
    }
}

/// A conversation: each tick types, Confirm (button 1) skips a typing line or moves to the next one.
struct Talk;

const LINES: [&str; 2] = ["The bridge is out.", "Take the ferry."];

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct TalkState {
    line: usize,
    writer: Typewriter,
    ui: UiState,
}

impl Game for Talk {
    type Config = u16;
    type State = TalkState;
    const NAME: &'static str = "talk";
    const TICK_RATE: u32 = 60;

    fn init(cps: &u16, _seed: u32) -> Result<TalkState, ConfigError> {
        Ok(TalkState {
            line: 0,
            writer: Typewriter::new(*cps),
            ui: UiState::default(),
        })
    }

    fn tick(s: &mut TalkState, inputs: &Inputs, _: &mut TickCtx) {
        s.writer.advance();
        if inputs.players[0].buttons & 1 != 0 && s.line < LINES.len() {
            if s.writer.done(LINES[s.line], Self::TICK_RATE) {
                s.line += 1;
                s.writer.restart();
            } else {
                s.writer.skip();
            }
        }
    }

    fn hash(s: &TalkState, h: &mut StateHasher) {
        h.write_u32(s.line as u32);
        s.writer.hash(h);
    }

    fn draw(_: &TalkState, _: &mut DrawList) {}

    fn view(_: &TalkState) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(10),
        }
    }

    fn ui(s: &TalkState, ui: &mut UiTree) {
        ui.begin(&s.ui);
        if let Some(line) = LINES.get(s.line) {
            ui.screen(WidgetId::of("talk", 0), Place::safe(Anchor::Bottom), |n| {
                let shown = s.writer.visible(line, Self::TICK_RATE);
                dialogue_box(
                    n,
                    Some("Ferryman"),
                    shown,
                    s.writer.done(line, Self::TICK_RATE),
                );
            });
        }
    }
}

fn press(on: bool) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = u16::from(on);
    inputs
}

#[test]
fn a_conversation_replays_exactly() {
    let script: Vec<Inputs> = (0..200)
        .map(|t| press(t == 10 || t == 12 || t == 150))
        .collect();
    let mut session = Session::<Talk>::new(15, 7, 10).unwrap();
    for inputs in &script {
        session.step(inputs);
    }
    assert_eq!(
        session.state().line,
        2,
        "skipped line one, advanced, then advanced past line two"
    );
    let replay = session.record();
    assert_eq!(game::replay::verify::<Talk>(&replay).unwrap(), None);

    let mut early = Session::<Talk>::new(15, 7, 10).unwrap();
    early.step(&press(false));
    early.step(&press(true));
    assert!(early.state().writer.skipped, "a confirm while typing skips");
    assert_eq!(early.state().line, 0);
}

#[test]
fn the_box_is_made_of_existing_widgets() {
    let mut s = Talk::init(&15, 0).unwrap();
    s.writer.skip();
    let tree = UiTree::of::<Talk>(&s);
    let w = tree.widgets();
    let roles: Vec<Role> = w.iter().map(|w| w.role).collect();
    assert_eq!(
        roles,
        [
            Role::Screen,
            Role::Column,
            Role::Label,
            Role::Label,
            Role::Rich
        ]
    );
    assert_eq!(w[1].class, Some("dialog"));
    assert_eq!(w[1].width, Size::Percent(90));
    assert_eq!(w[2].class, Some("heading"));
    assert_eq!((w[3].max_lines, w[3].min[1]), (BODY_LINES, BODY_MIN_HEIGHT));
    assert_eq!(w[3].width, Size::Fill(1));
    assert_eq!(w[4].class, Some("small"));
    assert!(tree.warnings().is_empty());
    assert!(
        tree.focus_order().is_empty(),
        "nothing in the box takes focus"
    );

    let typing = Talk::init(&15, 0).unwrap();
    let roles: Vec<Role> = UiTree::of::<Talk>(&typing)
        .widgets()
        .iter()
        .map(|w| w.role)
        .collect();
    assert_eq!(
        roles,
        [
            Role::Screen,
            Role::Column,
            Role::Label,
            Role::Label,
            Role::Rich
        ]
    );
    let tree = UiTree::of::<Talk>(&typing);
    assert!(
        !tree.widgets()[4]
            .spans
            .iter()
            .any(|s| matches!(s, game::widget::Span::Prompt(_))),
        "no prompt while typing, but its row stays"
    );
}
