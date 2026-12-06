use game::{Game, Inputs, TickCtx};
use physics::BodyId;
use playground::scenes::{STACK_WALL_INNER_X, STACK_WALL_TOP};
use playground::{Playground, PlaygroundConfig, PlaygroundState, Scene};

fn raw(position: physics::WorldPos, axis: usize) -> i32 {
    let position = position.rebase();
    ((i64::from(position.chunk[axis]) << fixed::CHUNK_SHIFT)
        + i64::from(position.local[axis].raw())) as i32
}

fn run(ball_speed: i32, ticks: u32) -> PlaygroundState {
    let config = PlaygroundConfig {
        scene: Scene::Stack,
        ball_speed,
        ..PlaygroundConfig::default()
    };
    let mut state = Playground::init(&config, 9).unwrap();
    for tick in 0..ticks {
        let mut ctx = TickCtx::new(9, tick);
        Playground::tick(&mut state, &Inputs::default(), &mut ctx);
    }
    state
}

#[test]
fn the_ball_hits_low_enough_that_at_least_two_boxes_rotate() {
    let after = run(40, 300);
    let turned = (2..=7)
        .filter(|id| {
            let rotation = after.world.body(BodyId(*id)).unwrap().pose.rotation;
            i64::from(rotation.0).abs() > 1_000_000
        })
        .count();
    assert!(turned >= 2, "only {turned} boxes rotated");
}

#[test]
fn the_ball_and_every_box_stay_between_the_stack_walls_at_both_speeds() {
    let wall = STACK_WALL_INNER_X.raw();
    let top = STACK_WALL_TOP.raw();
    for speed in [0, 200] {
        let state = run(speed, 480);
        for id in 2..=8 {
            let body = state.world.body(BodyId(id)).unwrap();
            let x = raw(body.pose.position, 0);
            let y = raw(body.pose.position, 1);
            assert!(
                (-wall..=wall).contains(&x),
                "body {id} at speed {speed} left the walls at x {x}"
            );
            assert!(
                y <= top && y >= -65_536,
                "body {id} at speed {speed} left the stack area at y {y}"
            );
        }
    }
}
