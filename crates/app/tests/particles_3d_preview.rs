//! The 3D particle preview is listed, plays from its config and controls, and shows every effect.

use app::registry::{agent_registry, agent_registry_with_previews};
use game::Inputs;
use game::d3::{DrawItem3d, DrawList3d};
use serde_json::json;

fn open(config: serde_json::Value) -> Box<dyn agent::registry::DynSession> {
    let registry = agent_registry_with_previews();
    let mut entries = registry.entries.iter();
    let entry = entries.find(|e| e.name == "particles_3d").unwrap();
    (entry.open)(config, 1).unwrap()
}

/// How many particles each cloud has.
fn clouds(session: &dyn agent::registry::DynSession) -> Vec<usize> {
    let mut list = DrawList3d::new();
    session.draw_3d(&mut list);
    let clouds = list.items().iter().filter_map(|(_, _, item)| match item {
        DrawItem3d::Particles { cloud } => Some(cloud.particles.len()),
        _ => None,
    });
    clouds.collect()
}

#[test]
fn it_is_a_preview_only() {
    let has = |registry: agent::Registry| registry.entries.iter().any(|e| e.name == "particles_3d");
    assert!(has(agent_registry_with_previews()));
    assert!(!has(agent_registry()));
}

#[test]
fn every_effect_shows_together_and_alone() {
    let after_a_second = |config| {
        let mut session = open(config);
        for _ in 0..60 {
            session.step(&Inputs::default());
        }
        clouds(session.as_ref()).len()
    };
    let mut sum = 0;
    for effect in [
        "fire",
        "smoke",
        "sparks",
        "magic",
        "dust",
        "explosion",
        "rain",
        "snow",
    ] {
        let alone = after_a_second(json!({ "effect": effect }));
        assert!(alone > 0, "{effect}");
        sum += alone;
    }
    assert_eq!(after_a_second(json!({})), sum);
}

#[test]
fn action_sets_off_the_explosion_and_the_axis_turns_the_camera() {
    let mut session = open(json!({ "effect": "explosion" }));
    session.step(&Inputs::default());
    assert!(clouds(session.as_ref()).is_empty());
    let eye = |session: &dyn agent::registry::DynSession| {
        let mut list = DrawList3d::new();
        session.draw_3d(&mut list);
        list.cameras()[0].eye
    };
    let before = eye(session.as_ref());
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = game::buttons::ACTION;
    inputs.players[0].axis = [1, 0];
    session.step(&inputs);
    assert_eq!(clouds(session.as_ref()), [48, 128, 32]);
    assert_ne!(eye(session.as_ref()), before);
}
