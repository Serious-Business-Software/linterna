use game::{Game, Inputs, TickCtx};
use playground::{Playground, PlaygroundConfig, Scene};

fn contact_tick(gravity: i32) -> u32 {
    let config = PlaygroundConfig {
        scene: Scene::Drop,
        gravity,
        ..PlaygroundConfig::default()
    };
    let mut state = Playground::init(&config, 2).unwrap();
    for tick in 0..180 {
        let mut ctx = TickCtx::new(2, tick);
        Playground::tick(&mut state, &Inputs::default(), &mut ctx);
    }
    state
        .first_contact_tick
        .expect("the ball touched the floor")
}

#[test]
fn stronger_gravity_lands_the_drop_ball_sooner() {
    let weak = contact_tick(5);
    let strong = contact_tick(30);
    assert!(strong < weak, "gravity 30 landed at {strong}, 5 at {weak}");
}
