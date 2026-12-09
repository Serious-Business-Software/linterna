//! The safe part of the world view (M-30): a game whose HUD lives in world space, such as a portrait game, is told
//! how far from its view's centre the screen reaches clear of the device's covered edges, through
//! `Game::draw_in`, which by default draws as `draw_on` does.

use fixed::{Fx, WorldPos};
use game::platform::{Platform, SafeView};
use game::{Color, DrawItem, DrawList, Game, Inputs, Shell, StateHasher, TickCtx, View};

struct Plain;

impl Game for Plain {
    type Config = ();
    type State = u32;
    const NAME: &'static str = "plain";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<u32, game::ConfigError> {
        Ok(0)
    }

    fn tick(_state: &mut u32, _inputs: &Inputs, _ctx: &mut TickCtx) {}

    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }

    fn draw(_state: &u32, out: &mut DrawList) {
        out.push(1, true, rect(0));
    }

    fn draw_on(_state: &u32, platform: &Platform, out: &mut DrawList) {
        out.push(2, true, rect(i32::from(platform.mobile)));
    }

    fn view(_state: &u32) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(100),
        }
    }
}

/// Draws a mark at the top of the safe view.
struct Framed;

impl Game for Framed {
    type Config = ();
    type State = u32;
    const NAME: &'static str = "framed";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<u32, game::ConfigError> {
        Ok(0)
    }

    fn tick(_state: &mut u32, _inputs: &Inputs, _ctx: &mut TickCtx) {}

    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }

    fn draw(_state: &u32, out: &mut DrawList) {
        out.push(1, true, rect(0));
    }

    fn draw_in(_state: &u32, _platform: &Platform, view: &SafeView, out: &mut DrawList) {
        out.push(3, true, rect(view.top));
    }

    fn view(_state: &u32) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(100),
        }
    }
}

fn rect(y: i32) -> DrawItem {
    DrawItem::Rect {
        center: WorldPos::from_units(Fx::ZERO, Fx::from_int(y)),
        half: fixed::Vec2Fx::new(Fx::ONE, Fx::ONE),
        color: Color::White,
    }
}

fn ids(list: &DrawList) -> Vec<u32> {
    list.items().iter().map(|(id, _, _)| *id).collect()
}

#[test]
fn the_default_safe_view_is_empty() {
    assert_eq!(
        SafeView::default(),
        SafeView {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0
        }
    );
    assert!(SafeView::default().is_empty());
    let view = SafeView {
        left: 585,
        top: 1132,
        right: 585,
        bottom: 1132,
    };
    assert!(!view.is_empty());
    assert_eq!(view.height(), 2264);
    assert_eq!(view.width(), 1170);
}

#[test]
fn draw_in_falls_back_to_draw_on() {
    let mut out = DrawList::default();
    let phone = Platform {
        mobile: true,
        ..Platform::default()
    };
    Plain::draw_in(&0, &phone, &SafeView::default(), &mut out);
    assert_eq!(ids(&out), vec![2]);
}

#[test]
fn a_game_reads_the_safe_view_in_draw_in() {
    let mut out = DrawList::default();
    let view = SafeView {
        left: 500,
        top: 1100,
        right: 500,
        bottom: 1000,
    };
    Framed::draw_in(&0, &Platform::default(), &view, &mut out);
    assert_eq!(ids(&out), vec![3]);
    let DrawItem::Rect { center, .. } = &out.items()[0].2 else {
        panic!("a rect")
    };
    assert_eq!(*center, WorldPos::from_units(Fx::ZERO, Fx::from_int(1100)));
}

#[test]
fn a_playing_shell_passes_the_safe_view_on() {
    let mut session = game::session::Session::<Shell<Framed>>::new((), 7, 1).unwrap();
    let mut start = Inputs::default();
    start.players[0].buttons = game::buttons::START;
    session.step(&start);
    session.step(&Inputs::default());
    assert_eq!(session.state().phase(), game::ShellPhase::Playing);
    let view = SafeView {
        left: 1,
        top: 7,
        right: 1,
        bottom: 7,
    };
    let mut out = DrawList::default();
    Shell::<Framed>::draw_in(session.state(), &Platform::default(), &view, &mut out);
    assert_eq!(ids(&out), vec![3]);
}
