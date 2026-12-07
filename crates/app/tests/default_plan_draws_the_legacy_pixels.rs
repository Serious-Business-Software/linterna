//! Conformance test 1 of the render contract: every existing render golden is unchanged, and each registered game
//! captured through `Capturer::capture_frame` at a fixed tick equals the legacy `capture_with_ambient` byte for byte
//! on the same adapter, with `legacy_path` set.

use app::registry::agent_registry_with_previews;
use game::render::RenderPlan;
use game::session::Session;
use game::{DrawList, Game, Inputs};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::pipeline::clear_color;
use runtime::config::SNAPSHOT_EVERY;

/// FNV-1a (64 bit) of every PNG under `crates/*/tests/data` when the render contract landed.
const GOLDENS: [(&str, u64); 7] = [
    ("render/tests/data/light-one.png", 0x32380d340e959ce1),
    ("render/tests/data/light-two.png", 0xb44356a573c01bdd),
    ("render/tests/data/nineslice-atlas.png", 0xcb67bb8e839a6c30),
    ("render/tests/data/sprite-atlas.png", 0x1fbe1a6a0a30924d),
    ("render/tests/data/sprite-scene.png", 0xc09e7a9d6101c31e),
    ("render/tests/data/text-scene.png", 0x14c5992de2015e38),
    ("render/tests/data/transform-atlas.png", 0x4136d4f5e8356dc0),
];

const TICKS: u32 = 45;
const SIZE: [u32; 2] = [96, 54];

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}

#[test]
fn existing_render_goldens_are_unchanged() {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for (path, hash) in GOLDENS {
        let bytes = std::fs::read(crates.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
        assert_eq!(fnv1a(&bytes), hash, "{path} changed");
    }
}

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
fn every_registered_game_captures_identically_through_capture_frame() {
    let registry = agent_registry_with_previews();
    let mut names: Vec<&str> = registry.entries.iter().map(|e| e.name).collect();
    names.sort_unstable();
    let mut covered = vec![
        "pong",
        "lantern",
        "survival",
        "particles",
        "physics-fixture",
        "dodge",
        "platformer",
        "popfall",
        "warren",
        "wickwood",
        "garland",
    ];
    covered.sort_unstable();
    assert_eq!(names, covered, "a registered game is not covered here");
    let mut c = Capturer::new().unwrap();
    check::<pong::Pong>(&mut c, "pong");
    check::<lantern::Lantern>(&mut c, "lantern");
    check::<survival::SurvivalRun>(&mut c, "survival");
    check::<app::particles_preview::Particles>(&mut c, "particles");
    check::<physics::fixture::PhysicsFixture>(&mut c, "physics-fixture");
    check::<samples::dodge::Dodge>(&mut c, "dodge");
    check::<samples::platformer::Platformer>(&mut c, "platformer");
    check::<samples::popfall::Popfall>(&mut c, "popfall");
    check::<warren::Warren>(&mut c, "warren");
    check::<wickwood::Wickwood>(&mut c, "wickwood");
    check::<garland::Garland>(&mut c, "garland");
}
