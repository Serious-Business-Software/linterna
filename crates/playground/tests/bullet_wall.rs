//! The bullet scene fires five balls at a wall one tile thick; at every speed on the slider none passes it.

use fixed::{Fx, WorldPos};
use game::{DrawItem, DrawList, Game, Inputs, TickCtx};
use physics::BodyId;
use playground::scenes::{BULLET_BALLS, BULLET_WALL_X};
use playground::{Playground, PlaygroundConfig, Scene};

fn x_of(state: &playground::PlaygroundState, id: u64) -> Option<i32> {
    let body = state.world.body(BodyId(id))?;
    Some(
        WorldPos::from_units(Fx::ZERO, Fx::ZERO)
            .delta_to(body.pose.position)
            .x
            .raw(),
    )
}

#[test]
fn no_ball_passes_the_one_tile_wall_at_any_slider_speed() {
    let near_side = Fx::from_int(BULLET_WALL_X).raw() - Fx::ONE.raw() / 4;
    for ball_speed in (0..=200).step_by(20) {
        let config = PlaygroundConfig {
            scene: Scene::Bullet,
            ball_speed,
            ..PlaygroundConfig::default()
        };
        let mut state = Playground::init(&config, 3).unwrap();
        let mut farthest = i32::MIN;
        for tick in 0..300 {
            let mut ctx = TickCtx::new(3, tick);
            Playground::tick(&mut state, &Inputs::default(), &mut ctx);
            for id in BULLET_BALLS {
                if let Some(x) = x_of(&state, id) {
                    assert!(
                        // Balls piling against the wall overlap it slightly for a tick while the solver separates
                        // them; 1/8 of a unit allows that and still catches any ball passing into the wall.
                        x <= near_side + Fx::ONE.raw() / 8,
                        "speed {ball_speed} tick {tick} ball {id} at {x}, past the wall's near side {near_side}"
                    );
                    farthest = farthest.max(x);
                }
            }
        }
        if ball_speed >= 100 {
            assert!(
                farthest >= near_side - Fx::ONE.raw() / 8,
                "speed {ball_speed}: no ball reached the wall (farthest {farthest})"
            );
        }
    }
}

#[test]
fn the_bullet_scene_draws_its_wall_and_fired_balls() {
    let config = PlaygroundConfig {
        scene: Scene::Bullet,
        ball_speed: 120,
        ..PlaygroundConfig::default()
    };
    let mut state = Playground::init(&config, 3).unwrap();
    for tick in 0..120 {
        let mut ctx = TickCtx::new(3, tick);
        Playground::tick(&mut state, &Inputs::default(), &mut ctx);
    }
    let mut out = DrawList::default();
    Playground::draw(&state, &mut out);
    let tiles = out
        .items()
        .iter()
        .filter(|(_, _, item)| matches!(item, DrawItem::Rect { .. }))
        .count();
    let balls = out
        .items()
        .iter()
        .filter(|(_, _, item)| matches!(item, DrawItem::Circle { radius, .. } if *radius == Fx::ONE.div(Fx::from_int(4))))
        .count();
    assert!(tiles >= 5, "only {tiles} tiles drawn");
    assert!(balls >= 2, "only {balls} fired balls drawn by tick 120");
}
