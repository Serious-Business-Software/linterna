//! The window and the web player draw a `GameFrame` through the composer (render contract, Fixed rule 14): the frame
//! a runner builds pairs its two draw lists with its two plans and carries the game's view, background, ambient,
//! tick, tick rate and the interpolation fraction.

use fixed::{Fx, WorldPos};
use game::render::{CameraDesc, CameraId, RenderPlan};
use game::{Color, ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use runtime::plans::Plans;

struct Lit;

fn view(s: u32) -> View {
    View {
        center: WorldPos::from_units(Fx::from_int(s as i32), Fx::ZERO),
        half_height: Fx::from_int(5),
    }
}

impl Game for Lit {
    type Config = u8;
    type State = u32;
    const NAME: &'static str = "lit";
    const TICK_RATE: u32 = 30;

    fn init(_: &u8, _: u32) -> Result<u32, ConfigError> {
        Ok(0)
    }

    fn tick(s: &mut u32, _: &Inputs, _: &mut TickCtx) {
        *s += 1;
    }

    fn hash(s: &u32, h: &mut StateHasher) {
        h.write_u32(*s);
    }

    fn draw(_: &u32, _: &mut DrawList) {}

    fn view(s: &u32) -> View {
        view(*s)
    }

    fn background(_: &u32) -> Option<Color> {
        Some(Color::Purple)
    }

    fn ambient(s: &u32) -> u8 {
        100 + *s as u8
    }

    fn render(s: &u32, plan: &mut RenderPlan) {
        plan.camera(CameraId(*s as u8), CameraDesc::new(view(*s)));
    }
}

#[test]
fn a_runner_frame_pairs_lists_and_plans_with_the_games_view() {
    let mut plans = Plans::new::<Lit>(&0);
    plans.advance::<Lit>(&1);
    let (prev, curr) = (DrawList::default(), DrawList::default());
    let frame = plans.frame::<Lit>(&1, [&prev, &curr], 7, 0.25);
    assert!(std::ptr::eq(frame.prev, &prev) && std::ptr::eq(frame.curr, &curr));
    assert!(std::ptr::eq(frame.prev_plan, &plans.prev) && std::ptr::eq(frame.plan, &plans.curr));
    assert_eq!(frame.prev_plan.cameras()[0].0, CameraId(0));
    assert_eq!(frame.plan.cameras()[0].0, CameraId(1));
    assert_eq!(frame.view, view(1));
    assert_eq!(frame.background, Some(Color::Purple));
    assert_eq!(frame.ambient, 101);
    assert_eq!((frame.tick, frame.tick_rate, frame.alpha), (7, 30, 0.25));
    assert!(!frame.is_legacy());
}
