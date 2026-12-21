//! Conformance test 23 of the UI toolkit contract over the engine's own catalog, with its widget-free fixture games
//! among the entries: every widget-free registered game declares no widgets, so with the UI path on (its tree laid out
//! and drawn after `Game::draw`, Fixed rule 17) its draw list and its capture are byte for byte what they were without
//! it.

use app::registry::agent_registry_with_previews;
use game::{DrawList, Inputs, RenderPlan};
use render::capture::Capturer;
use render::compose::GameFrame;
use ui::{Strings, Theme, UiEnv, UiView, draw, layout};

const SIZE: [u32; 2] = [320, 180];

const WIDGET_FREE: [&str; 7] = [
    "pong",
    "lantern",
    "particles",
    "physics-fixture",
    "dodge",
    "platformer",
    "skel_demo",
];

#[test]
fn the_fixture_games_capture_the_same_with_the_ui_path_on() {
    let registry = agent_registry_with_previews();
    let names: Vec<&str> = registry.entries.iter().map(|e| e.name).collect();
    for name in WIDGET_FREE {
        assert!(names.contains(&name), "{name} is not registered: {names:?}");
    }
    let (theme, env) = (Theme::default(), UiEnv::headless());
    let strings = Strings::new(None, &env.locale);
    let view = UiView::new();
    for entry in &registry.entries {
        let config = serde_json::from_str(entry.default_config).unwrap();
        let mut session = (entry.open)(config, 1).unwrap();
        for _ in 0..30 {
            session.step(&Inputs::default());
        }
        let mut plain = DrawList::default();
        session.draw(&mut plain);
        let tree = session.ui_tree();
        if WIDGET_FREE.contains(&entry.name) {
            assert!(tree.is_empty(), "{} declares no widgets", entry.name);
        } else if !tree.is_empty() {
            continue;
        }
        let (laid, warnings) = layout(&tree, &theme, &env, &strings, &view, None);
        assert!(warnings.is_empty(), "{}: {warnings:?}", entry.name);
        let mut with_ui = plain.clone();
        draw(&tree, &laid, &theme, &env, &strings, &view, &mut with_ui);
        assert_eq!(with_ui, plain, "{} draws the same list", entry.name);
        let mut plan = RenderPlan::default();
        session.render(&mut plan);
        let mut capturer = Capturer::with_shaders(session.shaders(), None).unwrap();
        let (view, background, ambient) = (session.view(), session.background(), session.ambient());
        let (tick, rate) = (session.tick(), session.tick_rate());
        let capture = |capturer: &mut Capturer, list: &DrawList| {
            let frame = GameFrame::still(list, &plan, view, background, ambient, tick, rate);
            capturer.capture_frame(&frame, SIZE).unwrap().0
        };
        let before = capture(&mut capturer, &plain);
        let after = capture(&mut capturer, &with_ui);
        assert_eq!([after.width, after.height], SIZE);
        assert!(
            after.pixels == before.pixels,
            "{} captures the same pixels",
            entry.name
        );
    }
}
