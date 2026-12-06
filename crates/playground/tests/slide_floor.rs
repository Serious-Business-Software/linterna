use game::{Game, Inputs, TickCtx};
use physics::BodyId;
use playground::scenes::{SLIDE_FLOOR_TOP, SLIDE_RIGHT_WALL_INNER_X, SLIDE_WALL_INNER_X};
use playground::{Playground, PlaygroundConfig, PlaygroundState, Scene};

fn raw(position: physics::WorldPos, axis: usize) -> i32 {
    let position = position.rebase();
    ((i64::from(position.chunk[axis]) << fixed::CHUNK_SHIFT)
        + i64::from(position.local[axis].raw())) as i32
}

fn run(friction: i32, ticks: u32) -> PlaygroundState {
    let config = PlaygroundConfig {
        scene: Scene::Slide,
        friction,
        ..PlaygroundConfig::default()
    };
    let mut state = Playground::init(&config, 3).unwrap();
    for tick in 0..ticks {
        let mut ctx = TickCtx::new(3, tick);
        Playground::tick(&mut state, &Inputs::default(), &mut ctx);
    }
    state
}

#[test]
fn the_three_boxes_start_spaced_along_the_ramp() {
    let state = Playground::init(
        &PlaygroundConfig {
            scene: Scene::Slide,
            ..PlaygroundConfig::default()
        },
        3,
    )
    .unwrap();
    let xs: Vec<i32> = (3..=5)
        .map(|id| raw(state.world.body(BodyId(id)).unwrap().pose.position, 0))
        .collect();
    assert!(xs[1] - xs[0] > 2 * 65_536, "the lower two boxes touch");
    assert!(xs[2] - xs[1] > 2 * 65_536, "the upper two boxes touch");
}

#[test]
fn slick_boxes_land_on_the_new_floor_and_stay_inside_its_wall() {
    let state = run(0, 420);
    let floor = SLIDE_FLOOR_TOP.raw();
    let wall = SLIDE_WALL_INNER_X.raw();
    let right_wall = SLIDE_RIGHT_WALL_INNER_X.raw();
    for id in 3..=5 {
        let body = state.world.body(BodyId(id)).unwrap();
        let y = raw(body.pose.position, 1);
        let x = raw(body.pose.position, 0);
        assert!(y < 0, "box {id} is still up on the ramp at {y}");
        assert!(
            y >= floor + 30_000,
            "box {id} at {y} fell below the floor top {floor}"
        );
        assert!(
            x >= wall + 30_000,
            "box {id} at {x} crossed the wall at {wall}"
        );
        assert!(
            x <= right_wall - 30_000,
            "box {id} at {x} crossed the right wall at {right_wall}"
        );
    }
}
