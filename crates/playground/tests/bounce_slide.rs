use fixed::StateHash;
use game::{Game, Inputs, StateHasher, TickCtx};
use physics::BodyId;
use playground::{Playground, PlaygroundConfig, PlaygroundState, Scene};

fn hash(state: &PlaygroundState) -> StateHash {
    let mut hasher = StateHasher::new();
    Playground::hash(state, &mut hasher);
    hasher.finish()
}

fn run(config: &PlaygroundConfig, ticks: u32) -> PlaygroundState {
    let mut state = Playground::init(config, 3).unwrap();
    for tick in 0..ticks {
        let mut ctx = TickCtx::new(3, tick);
        Playground::tick(&mut state, &Inputs::default(), &mut ctx);
    }
    state
}

fn scene(scene: Scene, bounciness: i32, friction: i32) -> PlaygroundConfig {
    PlaygroundConfig {
        scene,
        bounciness,
        friction,
        ..PlaygroundConfig::default()
    }
}

#[test]
fn bounce_and_slide_repeat_and_clones_continue_identically() {
    for config in [scene(Scene::Bounce, 60, 40), scene(Scene::Slide, 60, 40)] {
        let first = run(&config, 900);
        let second = run(&config, 900);
        assert_eq!(hash(&first), hash(&second), "{:?}", config.scene);

        let mut original = run(&config, 100);
        let mut copy = original.clone();
        for tick in 100..220 {
            let mut a = TickCtx::new(3, tick);
            let mut b = TickCtx::new(3, tick);
            Playground::tick(&mut original, &Inputs::default(), &mut a);
            Playground::tick(&mut copy, &Inputs::default(), &mut b);
            assert_eq!(hash(&original), hash(&copy), "{:?}", config.scene);
        }
    }
}

#[test]
fn zero_bounciness_lets_every_ball_sleep_within_ten_seconds() {
    let state = run(&scene(Scene::Bounce, 0, 40), 540);
    for id in 2..=6 {
        let ball = state.world.body(BodyId(id)).unwrap();
        assert!(ball.sleeping, "ball {id} is still awake");
    }
}

#[test]
fn a_bouncier_ball_reaches_a_higher_peak() {
    let low = run(&scene(Scene::Bounce, 10, 40), 360);
    let high = run(&scene(Scene::Bounce, 90, 40), 360);
    let sum = |state: &PlaygroundState| {
        state
            .bounce_peak_raw
            .iter()
            .map(|v| i64::from(*v))
            .sum::<i64>()
    };
    assert!(sum(&high) > sum(&low), "{} <= {}", sum(&high), sum(&low));
}

#[test]
fn boxes_slide_further_without_friction() {
    let start = Playground::init(&scene(Scene::Slide, 60, 0), 3).unwrap();
    let slick = run(&scene(Scene::Slide, 60, 0), 180);
    let sticky = run(&scene(Scene::Slide, 60, 100), 180);
    let travel = |before: &PlaygroundState, after: &PlaygroundState| {
        (3..=5)
            .map(|id| {
                let a = before.world.body(BodyId(id)).unwrap().pose.position.local[0];
                let b = after.world.body(BodyId(id)).unwrap().pose.position.local[0];
                i64::from(b.raw()) - i64::from(a.raw())
            })
            .map(i64::abs)
            .sum::<i64>()
    };
    let slick = travel(&start, &slick);
    let sticky = travel(&start, &sticky);
    assert!(slick > sticky, "slick {slick} <= sticky {sticky}");
}
