//! What a game may know about the device it runs on (F-154): touch or mobile, the input the player used last,
//! and the screen-space safe area, for drawing the right prompts in the right place; and the app going to the
//! background and coming back, which reach the tick as recorded inputs so replays and hashes stay exact.

use game::platform::{InputKind, Lifecycle, Platform, SafeArea};
use game::{DrawList, Game, Inputs, PlayerInput, TickCtx, buttons};

#[test]
fn the_default_platform_is_a_desktop_with_a_keyboard() {
    let p = Platform::default();
    assert!(!p.touch && !p.mobile);
    assert_eq!(p.last_input, InputKind::KeyboardMouse);
    assert_eq!(p.safe_area, SafeArea::default());
    assert!(!p.prefers_touch_prompts());
}

#[test]
fn touch_prompts_follow_the_last_input() {
    let mut p = Platform {
        touch: true,
        mobile: true,
        last_input: InputKind::Touch,
        safe_area: SafeArea {
            top: 0,
            bottom: 20,
            left: 44,
            right: 44,
        },
    };
    assert!(p.prefers_touch_prompts());
    p.last_input = InputKind::Controller;
    assert!(
        !p.prefers_touch_prompts(),
        "a pad in hand wants pad prompts"
    );
    p.last_input = InputKind::KeyboardMouse;
    assert!(!p.prefers_touch_prompts());
}

#[test]
fn the_safe_area_is_the_screen_less_its_insets() {
    let area = SafeArea {
        top: 10,
        bottom: 20,
        left: 30,
        right: 40,
    };
    assert_eq!(area.rect(), [30, 10, 1240, 700], "left, top, right, bottom");
}

#[test]
fn lifecycle_reaches_the_tick_as_player_one_bits() {
    let mut inputs = Inputs::default();
    assert_eq!(inputs.lifecycle(), None);
    inputs.players[0].buttons |= buttons::BACKGROUNDED;
    assert_eq!(inputs.lifecycle(), Some(Lifecycle::Backgrounded));
    inputs.players[0].buttons = buttons::RESUMED | buttons::ACTION;
    assert_eq!(inputs.lifecycle(), Some(Lifecycle::Resumed));
    inputs.players[1].buttons = buttons::BACKGROUNDED;
    inputs.players[0].buttons = 0;
    assert_eq!(inputs.lifecycle(), None, "only player one carries it");
}

#[test]
fn lifecycle_bits_survive_a_replay_round_trip() {
    let mut inputs = Inputs::default();
    inputs.players[0] = PlayerInput {
        axis: [0, 0],
        buttons: buttons::BACKGROUNDED,
    };
    let text = serde_json::to_string(&inputs).unwrap();
    let back: Inputs = serde_json::from_str(&text).unwrap();
    assert_eq!(back.lifecycle(), Some(Lifecycle::Backgrounded));
}

struct Prompted;

impl Game for Prompted {
    type Config = ();
    type State = ();
    const NAME: &'static str = "prompted";
    const TICK_RATE: u32 = 60;
    fn init(_: &(), _: u32) -> Result<(), game::ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut game::StateHasher) {}
    fn draw(_: &(), out: &mut DrawList) {
        out.push_in(game::Space::Screen, 1, false, dot());
    }
    fn view(_: &()) -> game::View {
        game::View {
            center: fixed::WorldPos::default(),
            half_height: fixed::Fx::ONE,
        }
    }
}

fn dot() -> game::DrawItem {
    game::DrawItem::Circle {
        center: fixed::WorldPos::default(),
        radius: fixed::Fx::ONE,
        color: game::Color::White,
    }
}

#[test]
fn draw_on_falls_back_to_draw() {
    let mut out = DrawList::default();
    Prompted::draw_on(&(), &Platform::default(), &mut out);
    assert_eq!(out.items().len(), 1);
}

#[test]
fn the_shell_pauses_when_the_app_goes_to_the_background() {
    use game::session::Session;
    use game::{Shell, ShellPhase};
    let mut session = Session::<Shell<Prompted>>::new((), 7, 1).unwrap();
    let mut start = Inputs::default();
    start.players[0].buttons = buttons::START;
    session.step(&start);
    session.step(&Inputs::default());
    assert_eq!(session.state().phase(), ShellPhase::Playing);
    let mut away = Inputs::default();
    away.players[0].buttons = buttons::BACKGROUNDED;
    session.step(&away);
    assert_eq!(session.state().phase(), ShellPhase::Paused);
}
