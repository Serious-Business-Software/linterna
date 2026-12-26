//! The picture of a whole game: what its drawing is told, what is named as left out, and how much work it takes.

mod atlas;

use atlas::{Art, at, atlas, half};
use fixed::Fx;
use game::one_bit::OneBit;
use game::render::RenderPlan;
use game::text::{Align, FontId};
use game::widget::{Anchor, Place};
use game::{
    Color, ConfigError, DrawItem, DrawList, Game, Inputs, Screen, Space, SpriteId, StateHasher,
    TickCtx, UiTree, View, WidgetId, d3,
};
use render_mono::{Kind, Painter, draw_ctx};
use std::sync::OnceLock;

const HANDHELD: Screen = Screen {
    size: [400, 240],
    ..Screen::LANDSCAPE
};

/// A field of tiles, a crowd and a score. Its state is how far the camera has gone.
struct Field;

/// A tile and a creature, both only black and white, and a grey creature.
fn art() -> SpriteId {
    static ART: OnceLock<SpriteId> = OnceLock::new();
    *ART.get_or_init(|| {
        atlas(&[
            Art::new([16, 16], 4, |x, y| {
                [if (x + y) % 5 == 0 { 0 } else { 255 }, 255]
            }),
            Art::new([24, 24], 8, |x, y| {
                let round = (x % 24).abs_diff(12).pow(2) + y.abs_diff(12).pow(2) < 130;
                [0, if round { 255 } else { 0 }]
            }),
            Art::new([24, 24], 8, |x, _| [(x * 5) as u8, 255]),
        ])
    })
}

impl Game for Field {
    type Config = ();
    type State = i32;
    const NAME: &'static str = "field";
    const TICK_RATE: u32 = 50;
    const SCREEN: Screen = HANDHELD;
    const ONE_BIT: Option<OneBit> = Some(OneBit::PATTERN);
    fn init(_: &(), _: u32) -> Result<i32, ConfigError> {
        Ok(0)
    }
    fn tick(state: &mut i32, _: &Inputs, _: &mut TickCtx) {
        *state += 1;
    }
    fn hash(state: &i32, h: &mut StateHasher) {
        h.write_i32(*state);
    }
    fn view(state: &i32) -> View {
        View {
            center: at(*state, 0),
            half_height: Fx::from_int(120),
        }
    }
    fn draw_with(state: &i32, ctx: &game::progress::DrawCtx, out: &mut DrawList) {
        let sprite = |which, frame, x, y, size| DrawItem::Sprite {
            center: at(x, y),
            half: half(size, size),
            sprite: SpriteId::new(art().atlas(), which),
            frame,
            flip_x: false,
            tint: Color::White,
            layer: 0,
        };
        for i in 0..375 {
            let [x, y] = [i % 25, i / 25];
            let tile = sprite(0, (i % 4) as u16, state + x * 16 - 192, y * 16 - 112, 16);
            out.push(i as u32, false, tile);
        }
        for i in 0..60 {
            let which = 1 + (i % 6 == 0) as u16;
            let (x, y) = (state + (i * 53) % 360 - 180, (i * 37) % 200 - 100);
            out.push(
                1000 + i as u32,
                false,
                sprite(which, (i % 8) as u16, x, y, 24),
            );
        }
        let score = DrawItem::Text {
            pos: at(4, 4),
            text: format!("Score 1200 at tick {}", ctx.tick),
            font: FontId::DEFAULT,
            px: 16,
            color: Color::Black,
            align: Align::Left,
            max_width: None,
            layer: 0,
        };
        out.push_in(Space::Screen, 2000, false, score);
    }
}

#[test]
fn a_full_screen_fits_the_budget() {
    let mut painter = Painter::new::<Field>().unwrap();
    painter.draw::<Field>(&0, 0);
    let held = painter.report().memory;
    assert!(held <= 256 * 1024, "{held} bytes of images and letters");
    for tick in 0..20 {
        painter.draw::<Field>(&(tick * 7), 7 * tick as u32);
        let work = painter.renderer().work();
        assert_eq!(work.items, 375 + 60 + 1);
        assert!(work.pixels < 4 * 400 * 240, "{work:?}");
        assert!(work.spans < 375 * 16 + 60 * 24 + 1000, "{work:?}");
        assert_eq!(painter.report().memory, held, "nothing is read twice");
        assert_eq!(painter.report().found().count(), 0);
    }
}

#[test]
fn every_host_tells_a_game_the_same() {
    let ctx = draw_ctx::<Field>(9);
    let window = ctx.window_view::<Field>();
    assert_eq!(window.shown, HANDHELD.frame_view());
    assert_eq!((window.shown, window.fold), (window.safe, None));
    assert_eq!((ctx.screen, ctx.tick), (Some(window.shown), 9));
    assert!(ctx.view.is_none() && ctx.services.is_none() && !ctx.platform.mobile);
}

/// A game that asks for everything a one-bit picture leaves out before it is drawn.
struct Greedy;

impl Game for Greedy {
    type Config = ();
    type State = bool;
    const NAME: &'static str = "greedy";
    const TICK_RATE: u32 = 50;
    const SCREEN: Screen = HANDHELD;
    const ONE_BIT: Option<OneBit> = Some(OneBit::THRESHOLD);
    fn init(_: &(), _: u32) -> Result<bool, ConfigError> {
        Ok(true)
    }
    fn tick(_: &mut bool, _: &Inputs, _: &mut TickCtx) {}
    fn hash(state: &bool, h: &mut StateHasher) {
        h.write(state);
    }
    fn background(state: &bool) -> Option<Color> {
        state.then_some(Color::Black)
    }
    fn ambient(state: &bool) -> u8 {
        if *state { 90 } else { 255 }
    }
    fn render(state: &bool, plan: &mut RenderPlan) {
        if *state {
            plan.light_height(Fx::ONE);
        }
    }
    fn draw_3d(state: &bool, out: &mut d3::DrawList3d) {
        if *state {
            out.set_environment(d3::Environment3d::default());
        }
    }
    fn ui(state: &bool, ui: &mut UiTree) {
        if *state {
            ui.screen(
                WidgetId::of("menu", 0),
                Place::screen(Anchor::Center),
                |_| {},
            );
        }
    }
}

#[test]
fn what_a_game_asks_for_in_vain_is_named() {
    let mut painter = Painter::new::<Greedy>().unwrap();
    assert!(!painter.draw::<Greedy>(&true, 0).white(5, 5), "black");
    let named: Vec<_> = painter.report().found().collect();
    let want = [Kind::Ambient, Kind::Plan, Kind::Solid, Kind::Widget];
    assert_eq!(named, want.map(|kind| (kind, 1)));
    let messages = Kind::ALL.map(Kind::message);
    assert!(messages.iter().all(|m| m.len() > 20));
    assert!(painter.draw::<Greedy>(&false, 1).white(5, 5));
    assert_eq!(painter.report().found().count(), 0);
}
