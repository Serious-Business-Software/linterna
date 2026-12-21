//! The proof of the platform ports contract's first group (PP-5): Pong and Lantern, unchanged, drawn through the
//! software canvas beside today's pictures of the same moments.

use game::session::Session;
use game::{DrawList, Game, Inputs, RenderPlan};
use lantern::Lantern;
use pong::Pong;
use port::soft::SoftCanvas;
use port::{CanvasRenderer, Renderer, ScreenInfo};
use render::capture::Capturer;
use render::compare::diff;
use render::compose::GameFrame;
use serde_json::json;
use std::path::Path;

const SIZE: [u32; 2] = [1280, 720];

/// Plays `G` with nobody at the controls and compares its picture at each of `ticks`.
fn compare<G: Game>(config: serde_json::Value, ticks: [u32; 3]) {
    let mut session = Session::<G>::from_json(config, 1, 60).unwrap();
    let mut gpu = Capturer::new().unwrap();
    let mut canvas = CanvasRenderer::new(SoftCanvas::plain());
    canvas.resize(ScreenInfo::new(SIZE));
    for tick in ticks {
        while session.tick_index() < tick {
            session.step(&Inputs::default());
        }
        let (mut list, mut plan) = (DrawList::default(), RenderPlan::default());
        let state = session.state();
        G::draw(state, &mut list);
        G::render(state, &mut plan);
        let (view, back, ambient) = (G::view(state), G::background(state), G::ambient(state));
        let frame = GameFrame::still(&list, &plan, view, back, ambient, tick, G::TICK_RATE);
        let (want, _) = gpu.capture_frame(&frame, SIZE).unwrap();
        let report = canvas.draw(&frame).unwrap().unwrap();
        assert!(report.warnings.is_empty() && report.fallbacks.is_empty());
        let got = canvas.read().unwrap();
        for (picture, how) in [(&got, "canvas"), (&want, "wgpu")] {
            let name = format!("{}-{tick}-{how}.png", G::NAME);
            let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
            picture.write_png(&path).unwrap();
        }
        // A sample exactly between two texels may take either, and Lantern's tiles have many.
        let d = diff(&got, &want).unwrap();
        assert!(d.within_4 >= 0.99, "{} at tick {tick}: {d:?}", G::NAME);
    }
}

#[test]
fn pong_looks_the_same() {
    compare::<Pong>(json!({ "p1": "bot", "p2": "bot" }), [0, 300, 900]);
}

#[test]
fn lantern_looks_the_same() {
    compare::<Lantern>(json!({ "bot": true }), [0, 100, 600]);
}
