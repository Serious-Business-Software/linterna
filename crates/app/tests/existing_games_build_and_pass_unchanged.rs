//! Conformance test 33 of the render contract: every registered game builds unchanged, keeps the default render
//! plan and registers no shaders, through the agent's type-erased sessions as well.

use app::registry::agent_registry_with_previews;
use game::render::RenderPlan;
use game::{DrawList, Inputs};

#[test]
fn existing_games_build_and_pass_unchanged() {
    let registry = agent_registry_with_previews();
    let names: Vec<&str> = registry.entries.iter().map(|e| e.name).collect();
    for name in [
        "pong",
        "lantern",
        "survival",
        "dodge",
        "platformer",
        "popfall",
        "warren",
        "wickwood",
        "garland",
    ] {
        assert!(names.contains(&name), "{name} is not registered: {names:?}");
    }
    for entry in &registry.entries {
        let config = serde_json::from_str(entry.default_config).unwrap();
        let mut session = (entry.open)(config, 7).unwrap();
        let mut plan = RenderPlan::default();
        for tick in 0..90 {
            session.step(&Inputs::default());
            plan.clear();
            session.render(&mut plan);
            assert!(plan.is_default(), "{} at tick {tick}: {plan:?}", entry.name);
        }
        assert!(session.shaders().is_empty(), "{}", entry.name);
        let mut list = DrawList::default();
        session.draw(&mut list);
        let materials = (0..list.items().len()).filter(|&i| list.material(i).is_some());
        assert_eq!(materials.count(), 0, "{}", entry.name);
        let targets = list
            .items()
            .iter()
            .filter(|e| matches!(e.2, game::DrawItem::Target { .. }));
        assert_eq!(targets.count(), 0, "{}", entry.name);
    }
}
