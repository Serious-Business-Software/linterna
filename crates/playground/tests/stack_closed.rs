//! A fast ball can throw the top box upward, so the stack scene is a closed box: no body gets past the middle of a
//! wall or of the ceiling at any ball speed the slider allows (a hard hit may briefly press a box into a wall).

use fixed::{Fx, WorldPos};
use game::{Game, Inputs, TickCtx};
use physics::BodyId;
use playground::scenes::{STACK_CEILING_CENTER_Y, STACK_WALL_X};
use playground::{Playground, PlaygroundConfig, Scene};

#[test]
fn every_stack_body_stays_inside_the_box_at_every_ball_speed() {
    let origin = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
    for ball_speed in (0..=200).step_by(20) {
        let config = PlaygroundConfig {
            scene: Scene::Stack,
            ball_speed,
            ..PlaygroundConfig::default()
        };
        let mut state = Playground::init(&config, 1).unwrap();
        for tick in 0..470 {
            for id in 2..=8 {
                let body = state.world.body(BodyId(id)).unwrap();
                let at = origin.delta_to(body.pose.position);
                assert!(
                    at.x.raw().abs() < STACK_WALL_X.raw()
                        && at.y.raw() < STACK_CEILING_CENTER_Y.raw(),
                    "ball speed {ball_speed}: body {id} left the box at tick {tick}: {at:?}"
                );
            }
            let mut ctx = TickCtx::new(1, tick);
            Playground::tick(&mut state, &Inputs::default(), &mut ctx);
        }
    }
}
