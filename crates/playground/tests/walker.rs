use fixed::StateHash;
use game::{Game, Inputs, StateHasher, TickCtx};
use physics::Fx;
use playground::{Playground, PlaygroundConfig, PlaygroundState, Scene};

fn hash(state: &PlaygroundState) -> StateHash {
    let mut hasher = StateHasher::new();
    Playground::hash(state, &mut hasher);
    hasher.finish()
}

fn config(step_height: i32) -> PlaygroundConfig {
    PlaygroundConfig {
        scene: Scene::Walker,
        step_height,
        ..PlaygroundConfig::default()
    }
}

fn run(step_height: i32, ticks: u32) -> PlaygroundState {
    let mut state = Playground::init(&config(step_height), 5).unwrap();
    for tick in 0..ticks {
        let mut ctx = TickCtx::new(5, tick);
        Playground::tick(&mut state, &Inputs::default(), &mut ctx);
    }
    state
}

#[test]
fn the_walker_repeats_and_a_clone_continues_identically() {
    let first = run(10, 900);
    let second = run(10, 900);
    assert_eq!(hash(&first), hash(&second));

    let mut original = run(10, 200);
    let mut copy = original.clone();
    for tick in 200..360 {
        let mut a = TickCtx::new(5, tick);
        let mut b = TickCtx::new(5, tick);
        Playground::tick(&mut original, &Inputs::default(), &mut a);
        Playground::tick(&mut copy, &Inputs::default(), &mut b);
        assert_eq!(hash(&original), hash(&copy), "diverged at tick {tick}");
    }
}

#[test]
fn a_step_height_of_ten_climbs_the_one_tile_ledge() {
    let state = run(10, 360);
    assert!(
        state.walker_max_x_raw > Fx::from_int(2).raw(),
        "walker only reached raw {}",
        state.walker_max_x_raw
    );
}

#[test]
fn a_step_height_of_five_is_stopped_by_the_ledge() {
    let state = run(5, 360);
    assert!(
        state.walker_max_x_raw < Fx::ZERO.raw(),
        "walker crossed the ledge: raw {}",
        state.walker_max_x_raw
    );
    assert!(
        state.walker_max_x_raw > Fx::from_int(-7).raw(),
        "walker did not walk toward the ledge"
    );
}
