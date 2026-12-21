//! The garden sample has a browser page, so a shop can be tried in a browser with `cargo xtask web garden --test-store`.

use xtask::web::{GAMES, game};

#[test]
fn the_garden_page_has_the_canvas_and_the_fallback() {
    assert!(GAMES.iter().any(|g| g.name == "garden"));
    let files = game("garden").unwrap().files;
    let (_, html) = files
        .iter()
        .find(|(name, _)| *name == "index.html")
        .unwrap();
    for needle in [
        "<canvas id=\"game\"",
        "start(\"game\", \"garden\", 1, [])",
        "WebGPU or WebGL2",
        "./linterna_web.js",
        "--test-store",
    ] {
        assert!(html.contains(needle), "the page lacks {needle:?}");
    }
}
