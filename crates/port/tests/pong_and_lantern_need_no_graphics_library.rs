//! The proof of the platform ports contract's first group (PP-5): Pong and Lantern, unchanged, play and draw to a PNG
//! through the software canvas, and nothing they are built from is a window or a graphics library.

use game::session::Session;
use game::{Color, DrawList, Game, Inputs, RenderPlan};
use lantern::Lantern;
use pong::Pong;
use port::soft::SoftCanvas;
use port::{CanvasRenderer, Renderer, ScreenInfo};
use render_core::game_frame::GameFrame;
use render_core::image::RgbaImage;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// `ticks` of `G` with nobody at the controls, then its picture on the least a system can be.
fn played<G: Game>(config: serde_json::Value, ticks: u32) -> RgbaImage {
    let mut session = Session::<G>::from_json(config, 1, 60).unwrap();
    for _ in 0..ticks {
        session.step(&Inputs::default());
    }
    let before = session.hash();
    let (mut list, mut plan) = (DrawList::default(), RenderPlan::default());
    let state = session.state();
    G::draw(state, &mut list);
    G::render(state, &mut plan);
    let (view, background, ambient) = (G::view(state), G::background(state), G::ambient(state));
    let tick = session.tick_index();
    let frame = GameFrame::still(&list, &plan, view, background, ambient, tick, G::TICK_RATE);
    let mut renderer: Box<dyn Renderer> = Box::new(CanvasRenderer::new(SoftCanvas::plain()));
    renderer.resize(ScreenInfo::new([640, 360]));
    let report = renderer.draw(&frame).unwrap().unwrap();
    assert!(report.warnings.is_empty() && report.fallbacks.is_empty());
    assert_eq!(session.hash(), before);
    let picture = renderer.read().unwrap();
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{}-on-a-canvas.png", G::NAME));
    picture.write_png(&path).unwrap();
    picture
}

/// How many pixels show each colour.
fn colours(image: &RgbaImage) -> BTreeMap<[u8; 3], usize> {
    let mut counts = BTreeMap::new();
    for p in image.pixels.chunks_exact(4) {
        *counts.entry([p[0], p[1], p[2]]).or_default() += 1;
    }
    counts
}

#[test]
fn pong_draws_its_paddles_ball_and_score() {
    let bots = json!({ "p1": "bot", "p2": "bot" });
    let counts = colours(&played::<Pong>(bots, 300));
    // The background, then two white paddles of 10 by 60 pixels with the score, and the yellow ball.
    assert!(counts[&[63, 63, 80]] > 200_000, "{counts:?}");
    assert!(counts[&[255; 3]] >= 1200, "{counts:?}");
    let ball = counts[&Color::Yellow.srgb()];
    assert!((80..130).contains(&ball), "{ball}");
}

#[test]
fn lantern_draws_its_lit_maze() {
    let counts = colours(&played::<Lantern>(json!({ "bot": true }), 100));
    // Most of the maze is unexplored, and what the lantern lights is drawn from the atlas in many colours.
    let dark = counts[&Color::Black.srgb()];
    assert!(dark > 640 * 360 / 2, "{dark}");
    assert!(counts.len() > 40, "{}", counts.len());
}

/// Every package `root` is built from by `Cargo.lock`, tests and optional features included.
fn built_from(root: &str) -> BTreeSet<String> {
    let lock = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock");
    let lock = std::fs::read_to_string(lock).unwrap();
    let mut needs: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for package in lock.split("[[package]]").skip(1) {
        let quoted: Vec<&str> = package.split('"').skip(1).step_by(2).collect();
        let list = package.split_once("dependencies = [").map_or("", |d| d.1);
        let names = list.split('"').skip(1).step_by(2);
        let names = names.map(|n| n.split(' ').next().unwrap());
        needs.entry(quoted[0]).or_default().extend(names);
    }
    let (mut found, mut next) = (BTreeSet::new(), vec![root]);
    while let Some(name) = next.pop() {
        if found.insert(name.to_string()) {
            next.extend(&needs[name]);
        }
    }
    found
}

#[test]
fn nothing_here_is_a_window_or_a_graphics_library() {
    let graphics = ["wgpu", "winit", "naga", "ash", "glow", "render", "runtime"];
    let all = built_from("port");
    assert!(all.contains("pong") && all.contains("lantern") && all.contains("render_core"));
    let found: Vec<_> = graphics.iter().filter(|g| all.contains(**g)).collect();
    assert!(found.is_empty(), "{found:?}");
    // Not even sound: Pong's own is optional, and the lock file names it with the rest.
    let sound = ["cpal", "gilrs", "audio"];
    let core = built_from("render_core");
    assert!(!sound.iter().chain(&graphics).any(|g| core.contains(*g)));
    // The check can fail.
    assert!(built_from("render").contains("wgpu"));
}
