//! Conformance test 1 of the render contract over the engine's fixture games: Pong, Lantern, Dodge and Platformer,
//! captured through `Capturer::capture_frame` at a fixed tick, equal the legacy `capture_with_ambient` byte for byte on
//! the same adapter, with `legacy_path` set.

use app::registry::agent_registry_with_previews;
use game::render::RenderPlan;
use game::session::Session;
use game::{DrawList, Game, Inputs};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::pipeline::clear_color;
use runtime::config::SNAPSHOT_EVERY;

const TICKS: u32 = 45;
const SIZE: [u32; 2] = [96, 54];

fn check<G: Game>(capturer: &mut Capturer, name: &str) {
    let registry = agent_registry_with_previews();
    let entry = registry.get(name).unwrap();
    let config = serde_json::from_str(entry.default_config).unwrap();
    let mut session = Session::<G>::from_json(config, 7, SNAPSHOT_EVERY).unwrap();
    for _ in 0..TICKS {
        session.step(&Inputs::default());
    }
    let state = session.state();
    let mut list = DrawList::default();
    G::draw(state, &mut list);
    let mut plan = RenderPlan::default();
    G::render(state, &mut plan);
    let (view, background, ambient) = (G::view(state), G::background(state), G::ambient(state));
    let clear = clear_color(background);
    let legacy = capturer
        .capture_with_ambient(&list, &view, SIZE, clear, ambient)
        .unwrap();
    let tick = session.tick_index();
    let frame = GameFrame::still(&list, &plan, view, background, ambient, tick, G::TICK_RATE);
    assert!(frame.is_legacy(), "{name}");
    let (image, report) = capturer.capture_frame(&frame, SIZE).unwrap();
    assert!(report.legacy_path, "{name}");
    assert!(
        report.warnings.is_empty() && report.fallbacks.is_empty(),
        "{name}"
    );
    assert_eq!(
        [image.width, image.height],
        [legacy.width, legacy.height],
        "{name}"
    );
    assert!(
        image.pixels == legacy.pixels,
        "{name}: capture_frame differs from the legacy path"
    );
}

#[test]
fn the_fixture_games_capture_identically_through_capture_frame() {
    let mut c = Capturer::new().unwrap();
    check::<pong::Pong>(&mut c, "pong");
    check::<lantern::Lantern>(&mut c, "lantern");
    check::<samples::dodge::Dodge>(&mut c, "dodge");
    check::<samples::platformer::Platformer>(&mut c, "platformer");
}
