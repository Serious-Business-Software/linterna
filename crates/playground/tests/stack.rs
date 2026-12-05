use fixed::StateHash;
use game::{Game, Inputs, StateHasher, TickCtx};
use physics::BodyId;
use playground::{Playground, PlaygroundConfig, PlaygroundState, Scene};

fn hash(state: &PlaygroundState) -> StateHash {
    let mut hasher = StateHasher::new();
    Playground::hash(state, &mut hasher);
    hasher.finish()
}

fn config() -> PlaygroundConfig {
    PlaygroundConfig {
        scene: Scene::Stack,
        ..PlaygroundConfig::default()
    }
}

fn run(ticks: u32) -> PlaygroundState {
    let mut state = Playground::init(&config(), 9).unwrap();
    for tick in 0..ticks {
        let mut ctx = TickCtx::new(9, tick);
        Playground::tick(&mut state, &Inputs::default(), &mut ctx);
    }
    state
}

#[test]
fn the_stack_repeats_and_settles_before_the_ball_arrives() {
    assert_eq!(hash(&run(900)), hash(&run(900)));
    let state = run(110);
    for id in 2..=7 {
        assert!(
            state.world.body(BodyId(id)).unwrap().sleeping,
            "box {id} is still awake before the launch"
        );
    }
}

#[test]
fn the_launched_ball_knocks_the_sleeping_stack_over() {
    let before = run(110);
    let after = run(240);
    let top_before = before.world.body(BodyId(7)).unwrap().pose.position;
    let top_after = after.world.body(BodyId(7)).unwrap().pose.position;
    let moved = top_after.delta_to(top_before);
    assert!(
        moved.x.raw().abs() > 16_384 || moved.y.raw().abs() > 16_384,
        "the top box did not move: {moved:?}"
    );
    assert!(
        (2..=7).any(|id| !after.world.body(BodyId(id)).unwrap().sleeping),
        "the stack stayed asleep after the hit"
    );
}
