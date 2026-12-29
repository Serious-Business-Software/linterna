//! What frames cost reaches the drawing functions of a game and nothing that decides what happens in it.

use game::d3::DrawList3d;
use game::progress::DrawCtx;
use game::session::Session;
use game::{
    Color, ConfigError, DrawItem, DrawList, FrameCost, Fx, Game, Inputs, RunEnd, Shell, ShellPhase,
    StateHasher, TickCtx, View, WorldPos, buttons,
};
use std::marker::PhantomData;

/// Draws one dot for each whole millisecond that a frame costs, or a single dot without a cost.
struct Dots;

fn dots(ctx: &DrawCtx) -> i32 {
    ctx.cost.map_or(1, |cost| cost.frame_ms() as i32)
}

impl Game for Dots {
    type Config = ();
    type State = bool;
    const NAME: &'static str = "dots";
    const TICK_RATE: u32 = 60;
    const FRAME_COST: bool = true;

    fn init(_: &(), _: u32) -> Result<bool, ConfigError> {
        Ok(false)
    }

    fn tick(over: &mut bool, inputs: &Inputs, _: &mut TickCtx) {
        *over |= inputs.players[0].buttons & buttons::ACTION != 0;
    }

    fn hash(over: &bool, h: &mut StateHasher) {
        h.write_u32(u32::from(*over));
    }

    fn draw(_: &bool, _: &mut DrawList) {}

    fn draw_with(_: &bool, ctx: &DrawCtx, out: &mut DrawList) {
        for x in 0..dots(ctx) {
            let dot = DrawItem::Circle {
                center: WorldPos::from_units(Fx::from_int(x), Fx::ZERO),
                radius: Fx::ONE,
                color: Color::White,
            };
            out.push(x as u32, false, dot);
        }
    }

    fn draw_3d_with(_: &bool, ctx: &DrawCtx, out: &mut DrawList3d) {
        for x in 0..dots(ctx) {
            let line = game::d3::DebugLine3d {
                from: fixed::WorldPos3::ORIGIN,
                to: fixed::WorldPos3::from_units(Fx::from_int(x), Fx::ONE, Fx::ZERO),
                color: Color::White,
                xray: false,
            };
            out.push_debug_line(x as u32, line);
        }
    }

    fn view(_: &bool) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }

    fn run_end(over: &bool) -> Option<RunEnd> {
        over.then(|| RunEnd {
            title: "Over".into(),
            details: vec![],
        })
    }
}

fn ctx(cost: &FrameCost) -> DrawCtx<'_> {
    DrawCtx {
        cost: Some(cost),
        ..DrawCtx::plain()
    }
}

/// How many dots a game draws in 2D and 3D.
fn drawn<G: Game>(state: &G::State, ctx: &DrawCtx) -> [usize; 2] {
    let (mut flat, mut deep) = (DrawList::default(), DrawList3d::new());
    G::draw_with(state, ctx, &mut flat);
    G::draw_3d_with(state, ctx, &mut deep);
    [flat.items().len(), deep.debug_lines().len()]
}

#[test]
fn a_game_reads_milliseconds() {
    let cost = FrameCost::new(16_500_000, Some(4_250_000));
    assert_eq!((cost.frame_ms(), cost.gpu_ms()), (16.5, Some(4.25)));
    assert_eq!(FrameCost::new(8_000_000, None).gpu_ms(), None);
}

#[test]
fn pictures_that_must_come_out_the_same_have_no_cost() {
    assert!(DrawCtx::plain().cost.is_none());
    assert_eq!(drawn::<Dots>(&false, &DrawCtx::plain()), [1, 1]);
    let cost = FrameCost::new(7_000_000, None);
    assert_eq!(drawn::<Dots>(&false, &ctx(&cost)), [7, 7]);
}

fn press(run: &mut Session<Shell<Dots>>, held: u16) {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = held;
    run.step(&inputs);
    run.step(&Inputs::default());
}

#[test]
fn the_shell_hands_it_over_in_play_and_not_in_a_replay() {
    assert_eq!([Shell::<Dots>::FRAME_COST, pong_like()], [true, false]);
    let cost = FrameCost::new(7_000_000, None);
    let mut run = Session::<Shell<Dots>>::new((), 7, 1).unwrap();
    press(&mut run, buttons::START);
    assert_eq!(run.state().phase(), ShellPhase::Playing);
    assert_eq!(drawn::<Shell<Dots>>(run.state(), &ctx(&cost)), [7, 7]);
    for _ in 0..5 {
        press(&mut run, 0);
    }
    press(&mut run, buttons::ACTION);
    press(&mut run, buttons::START);
    assert_eq!(run.state().phase(), ShellPhase::Replaying);
    let [with, without] = [&ctx(&cost), &DrawCtx::plain()].map(|ctx| {
        let mut deep = DrawList3d::new();
        Shell::<Dots>::draw_3d_with(run.state(), ctx, &mut deep);
        deep.debug_lines().len()
    });
    assert_eq!([with, without], [1, 1]);
}

/// Whether a game that says nothing about it is measured.
fn pong_like() -> bool {
    struct Quiet;
    impl Game for Quiet {
        type Config = ();
        type State = ();
        const NAME: &'static str = "quiet";
        const TICK_RATE: u32 = 60;
        fn init(_: &(), _: u32) -> Result<(), ConfigError> {
            Ok(())
        }
        fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
        fn hash(_: &(), _: &mut StateHasher) {}
        fn draw(_: &(), _: &mut DrawList) {}
    }
    Quiet::FRAME_COST
}

struct Probe<T>(PhantomData<T>);

/// What a type cannot do, unless [`Probe`] itself says otherwise for those that can.
trait Cannot {
    const CLONE: bool = false;
    const SAVE: bool = false;
    const HASH: bool = false;
}

impl<T> Cannot for Probe<T> {}

impl<T: Clone> Probe<T> {
    const CLONE: bool = true;
}

impl<T: serde::Serialize> Probe<T> {
    const SAVE: bool = true;
}

impl<T: game::HashState> Probe<T> {
    const HASH: bool = true;
}

/// A state must be both cloned and saved.
#[test]
fn no_state_can_hold_it() {
    assert_eq!(
        [Probe::<u32>::CLONE, Probe::<u32>::SAVE, Probe::<u32>::HASH],
        [true; 3]
    );
    type Cost = Probe<FrameCost>;
    assert_eq!([Cost::CLONE, Cost::SAVE, Cost::HASH], [false; 3]);
}
