//! Runners keep the previous and the current tick's render plan exactly as they keep the two draw lists.

use fixed::{Fx, WorldPos};
use game::render::{CameraDesc, CameraId, RenderPlan, TargetDesc, TargetId};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use runtime::plans::Plans;

struct Counter;

fn view(n: i32) -> View {
    View {
        center: WorldPos::from_units(Fx::from_int(n), Fx::ZERO),
        half_height: Fx::from_int(4),
    }
}

impl Game for Counter {
    type Config = ();
    type State = i32;
    const NAME: &'static str = "counter";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<i32, ConfigError> {
        Ok(0)
    }
    fn tick(state: &mut i32, _inputs: &Inputs, _ctx: &mut TickCtx) {
        *state += 1;
    }
    fn hash(state: &i32, h: &mut StateHasher) {
        h.write_u32(*state as u32);
    }
    fn draw(_state: &i32, _out: &mut DrawList) {}
    fn view(state: &i32) -> View {
        view(*state)
    }
    /// One camera, and a target only on even ticks, so a plan left over from an earlier tick would show.
    fn render(state: &i32, plan: &mut RenderPlan) {
        plan.camera(CameraId(0), CameraDesc::new(view(*state)));
        if state % 2 == 0 {
            plan.target(TargetId(1), TargetDesc::new([8, 8], view(*state)));
        }
    }
}

fn plan_at(n: i32) -> RenderPlan {
    let mut plan = RenderPlan::default();
    Counter::render(&n, &mut plan);
    plan
}

#[test]
fn a_new_pair_starts_from_one_state() {
    let plans = Plans::new::<Counter>(&4);
    assert_eq!(plans.prev, plan_at(4));
    assert_eq!(plans.curr, plan_at(4));
}

#[test]
fn advancing_moves_the_current_plan_back_and_rebuilds_it_cleared() {
    let mut plans = Plans::new::<Counter>(&0);
    for n in 1..6 {
        plans.advance::<Counter>(&n);
        assert_eq!(plans.prev, plan_at(n - 1), "tick {n}");
        assert_eq!(plans.curr, plan_at(n), "tick {n}");
    }
    assert_eq!(plans.curr.targets().len(), 0);
    assert_eq!(plans.prev.targets().len(), 1);
}

#[test]
fn games_without_a_plan_keep_default_plans() {
    let mut plans =
        Plans::new::<game::Shell<Counter>>(&game::Shell::<Counter>::init(&(), 1).unwrap());
    assert!(plans.prev.is_default() && plans.curr.is_default());
    let state = game::Shell::<Counter>::init(&(), 1).unwrap();
    plans.advance::<game::Shell<Counter>>(&state);
    assert!(
        plans.curr.is_default(),
        "the shell's title screen uses the default plan"
    );
}
