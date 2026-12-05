//! The drop ball drifts sideways so its trail traces the bounce arcs, and the walker's floor tiles are drawn over the
//! slope so the part of the slope below the floor stays hidden.

use fixed::{Fx, WorldPos};
use game::{DrawItem, DrawList, Game, Inputs, TickCtx};
use physics::BodyId;
use playground::{Playground, PlaygroundConfig, PlaygroundState, Scene};

fn run(scene: Scene, ticks: u32) -> PlaygroundState {
    let config = PlaygroundConfig {
        scene,
        ..PlaygroundConfig::default()
    };
    let mut state = Playground::init(&config, 5).unwrap();
    for tick in 0..ticks {
        let mut ctx = TickCtx::new(5, tick);
        Playground::tick(&mut state, &Inputs::default(), &mut ctx);
    }
    state
}

fn ball_x(state: &PlaygroundState) -> i32 {
    let at = state.world.body(BodyId(2)).unwrap().pose.position;
    WorldPos::from_units(Fx::ZERO, Fx::ZERO)
        .delta_to(at)
        .x
        .raw()
}

#[test]
fn the_drop_ball_drifts_right_and_stays_over_the_floor() {
    let start = ball_x(&run(Scene::Drop, 0));
    let mut previous = start;
    for ticks in (30..300).step_by(30) {
        let x = ball_x(&run(Scene::Drop, ticks));
        assert!(x > previous, "the ball stopped drifting by tick {ticks}");
        assert!(
            x < Fx::from_int(11).raw(),
            "the ball passed the floor's end at tick {ticks}"
        );
        previous = x;
    }
    assert!(
        previous - start > Fx::from_int(8).raw(),
        "the ball drifted only {} raw units",
        previous - start
    );
}

#[test]
fn walker_tiles_are_drawn_after_the_slope() {
    let state = run(Scene::Walker, 0);
    let mut out = DrawList::default();
    Playground::draw(&state, &mut out);
    let items = out.items();
    let slope = items
        .iter()
        .position(|(_, _, item)| matches!(item, DrawItem::RectEx { .. }))
        .expect("the slope is drawn");
    let first_tile = items
        .iter()
        .position(|(_, _, item)| matches!(item, DrawItem::Rect { .. }))
        .expect("tiles are drawn");
    assert!(
        slope < first_tile,
        "the slope (item {slope}) is drawn after the first tile (item {first_tile})"
    );
}
