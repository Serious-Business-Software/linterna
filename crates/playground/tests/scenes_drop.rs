use fixed::StateHash;
use game::{Game, Inputs, StateHasher, TickCtx};
use playground::{Playground, PlaygroundConfig, PlaygroundState};

fn hash(state: &PlaygroundState) -> StateHash {
    let mut hasher = StateHasher::new();
    Playground::hash(state, &mut hasher);
    hasher.finish()
}

fn run(config: &PlaygroundConfig, ticks: u32) -> PlaygroundState {
    let mut state = Playground::init(config, 7).unwrap();
    for tick in 0..ticks {
        let mut ctx = TickCtx::new(7, tick);
        Playground::tick(&mut state, &Inputs::default(), &mut ctx);
    }
    state
}

#[test]
fn the_drop_scene_repeats_and_its_clone_continues_identically() {
    let config = PlaygroundConfig::default();
    let first = run(&config, 900);
    let second = run(&config, 900);
    assert_eq!(hash(&first), hash(&second));
    assert!(
        run(&config, 180).first_contact_tick.is_some(),
        "the drop ball reaches the floor"
    );

    let mut original = run(&config, 120);
    let mut copy = original.clone();
    assert_eq!(hash(&original), hash(&copy));
    for tick in 120..260 {
        let mut a = TickCtx::new(7, tick);
        let mut b = TickCtx::new(7, tick);
        Playground::tick(&mut original, &Inputs::default(), &mut a);
        Playground::tick(&mut copy, &Inputs::default(), &mut b);
        assert_eq!(hash(&original), hash(&copy), "diverged at tick {tick}");
    }
}
