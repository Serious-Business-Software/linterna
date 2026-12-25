//! The saved jump tool's sliders keep the platformer playable from end to end, and nothing passes through a solid.

use linterna::fixed::rand;
use linterna::prelude::*;
use samples::platformer::{HALF, Platformer, PlatformerConfig, PlatformerState, SOLIDS};
use serde_json::{Value, json};

/// Each slider's pointer, and what the config holds at its two ends.
fn sliders() -> Vec<(String, [i32; 2])> {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/jump.tool.json");
    let tool: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let blocks = tool["blocks"].as_array().unwrap().iter();
    let end = |block: &Value, key: &str| Fx::parse(block[key].as_str().unwrap()).unwrap().raw();
    blocks
        .map(|block| {
            let pointer = block["slider"].as_str().unwrap().to_string();
            (pointer, [end(block, "min"), end(block, "max")])
        })
        .collect()
}

fn hold(axis: i32, jump: bool) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0] = PlayerInput {
        axis: [axis as i8, 0],
        buttons: if jump { buttons::ACTION } else { 0 },
    };
    inputs
}

fn start(config: &Value) -> Session<Platformer> {
    let config: PlatformerConfig = serde_json::from_value(config.clone()).unwrap();
    Session::new(config, 1, 60).unwrap()
}

fn default() -> Value {
    serde_json::to_value(PlatformerConfig::default()).unwrap()
}

fn inside(pos: Vec2Fx) -> bool {
    SOLIDS.iter().any(|solid| {
        let [l, b, r, t] = solid.map(Fx::from_int);
        pos.x - HALF.x < r && pos.x + HALF.x > l && pos.y - HALF.y < t && pos.y + HALF.y > b
    })
}

/// Whether the player went through a solid from `a` to `b`: across, then up or down, as a tick moves.
fn passed_through(a: &PlatformerState, b: &PlatformerState) -> bool {
    let corner = Vec2Fx::new(b.pos.x, a.pos.y);
    [(a.pos, corner), (corner, b.pos)]
        .into_iter()
        .any(|(from, to)| {
            let way = to - from;
            (0..=16).any(|k| inside(from + way.scale(Fx::ratio(k, 16))))
        })
}

#[test]
fn at_each_end_of_each_slider_the_jump_stays_on_the_screen_and_the_gap_can_be_crossed() {
    let sliders = sliders();
    assert_eq!(sliders.len(), 4);
    for (pointer, ends) in &sliders {
        for end in ends {
            let mut config = default();
            *config.pointer_mut(pointer).unwrap() = json!(end);
            let mut session = start(&config);
            let (coin, edge) = (Fx::from_int(9), Fx::from_int(4));
            // Once on the spot, under the open sky.
            let mut top = Fx::ZERO;
            for tick in 0..300 {
                session.step(&hold(0, tick == 60));
                top = top.max(session.state().pos.y + HALF.y);
            }
            assert!(session.state().on_ground);
            for _ in 0..900 {
                let state = session.state();
                let to = coin - state.pos.x;
                let go = to > state.config.run_speed || to < -state.config.run_speed;
                // Off the edge as late as the foot allows.
                let jump = state.pos.x <= edge && state.pos.x + state.config.run_speed > edge;
                let axis = if go { to.signum() } else { 0 };
                session.step(&hold(axis, jump));
            }
            let state = session.state();
            assert_eq!((state.falls, state.coins), (0, 0b100), "{pointer} {end}");
            // The view is 9 up and down from 3.
            assert!(
                top > Fx::ratio(3, 2) && top < Fx::from_int(12),
                "{pointer} {end}"
            );
        }
    }
}

#[test]
fn nothing_passes_through_a_solid_at_any_ends_together() {
    let sliders = sliders();
    for corner in 0..1usize << sliders.len() {
        let mut config = default();
        for (i, (pointer, ends)) in sliders.iter().enumerate() {
            *config.pointer_mut(pointer).unwrap() = json!(ends[corner >> i & 1]);
        }
        // On the ground, and from high enough over each ledge to fall as fast as can be, to land in another place in
        // each corner's steps.
        let high = 85 + corner as i32;
        for (seed, from) in [[-10, 1], [-2, high], [4, high], [9, high], [-11, high]]
            .into_iter()
            .enumerate()
        {
            config["start"] = json!(from);
            let mut session = start(&config);
            let mut landed = 0;
            for tick in 0..1500u32 {
                let before = session.state().clone();
                // Straight down first, then any way, held for a while.
                let draw = rand(seed as u32, tick / 24, corner as u32, 1);
                let axis = if landed == 0 {
                    0
                } else {
                    (draw % 3) as i32 - 1
                };
                session.step(&hold(axis, draw & 64 != 0));
                let after = session.state();
                landed += u32::from(after.on_ground);
                if after.falls == before.falls {
                    assert!(
                        !passed_through(&before, after),
                        "{config} {before:?} {after:?}"
                    );
                }
            }
            assert!(landed > 0, "{config}");
        }
    }
}
