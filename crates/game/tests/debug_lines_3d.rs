//! Debug lines are kept in a 3D draw list beside its items, up to a limit, and never reach the state.

use fixed::{Fx, WorldPos3};
use game::d3::{DebugLine3d, DrawList3d};
use game::session::Session;
use game::{Color, ConfigError, Game, Inputs, StateHasher, TickCtx};

fn line(x: i32) -> DebugLine3d {
    DebugLine3d {
        from: WorldPos3::ORIGIN,
        to: WorldPos3::from_units(Fx::from_int(x), Fx::ZERO, Fx::ZERO),
        color: Color::Red,
        xray: false,
    }
}

#[test]
fn a_list_with_only_lines_is_not_empty_until_it_is_cleared() {
    let mut list = DrawList3d::new();
    assert!(list.is_empty() && list.debug_lines().is_empty());
    list.push_debug_line(7, line(1));
    list.push_debug_line(7, line(2));
    assert!(!list.is_empty());
    assert!(list.items().is_empty());
    assert_eq!(list.debug_lines(), [(7, line(1)), (7, line(2))]);
    assert_ne!(list, DrawList3d::new());
    list.clear();
    assert!(list.is_empty() && list.debug_lines().is_empty());
}

#[test]
fn lines_past_the_limit_are_left_out() {
    let mut list = DrawList3d::new();
    for _ in 0..DrawList3d::MAX_DEBUG_LINES {
        list.push_debug_line(1, line(1));
    }
    list.push_debug_line(2, line(2));
    assert_eq!(list.debug_lines().len(), DrawList3d::MAX_DEBUG_LINES);
    assert_eq!(list.debug_lines().last(), Some(&(1, line(1))));
}

/// Counts its ticks, and draws a line when `LINES`.
struct Counter<const LINES: bool>;

impl<const LINES: bool> Game for Counter<LINES> {
    type Config = ();
    type State = u32;
    const NAME: &'static str = "debug_lines";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _: u32) -> Result<u32, ConfigError> {
        Ok(0)
    }

    fn tick(state: &mut u32, _: &Inputs, _: &mut TickCtx) {
        *state += 1;
    }

    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }

    fn draw(_: &u32, _: &mut game::DrawList) {}

    fn draw_3d(state: &u32, out: &mut DrawList3d) {
        if LINES {
            out.push_debug_line(1, line(*state as i32));
        }
    }
}

fn hashes<G: Game<Config = (), State = u32>>() -> Vec<String> {
    let mut session = Session::<G>::new((), 1, 60).unwrap();
    let step = |_| {
        G::draw_3d(session.state(), &mut DrawList3d::new());
        session.step(&Inputs::default());
        format!("{:?}", session.hash())
    };
    (0..5).map(step).collect()
}

#[test]
fn drawing_lines_leaves_the_state_hash_alone() {
    assert_eq!(hashes::<Counter<true>>(), hashes::<Counter<false>>());
}
