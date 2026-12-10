//! Knockabout's web page: the canvas behind a Play button, both players' keys and the switches, and the module
//! started as "knockabout".

use xtask::web::knockabout_page;

#[test]
fn the_knockabout_page_has_the_canvas_the_play_button_and_every_key() {
    let html = knockabout_page();
    for needle in [
        "<title>Knockabout, running in Linterna</title>",
        "<h1>Knockabout, running in Linterna</h1>",
        "<canvas id=\"game\"",
        ">Play<",
        "<h2>Controls</h2>",
        "<kbd>F</kbd>",
        "<kbd>G</kbd>",
        "<kbd>K</kbd>",
        "<kbd>L</kbd>",
        "<kbd>Enter</kbd>",
        "<kbd>Backspace</kbd>",
        "<kbd>R</kbd>",
        "<kbd>1</kbd> hit stop",
        "<kbd>0</kbd>",
        "id=\"fallback\"",
        "start(\"game\", \"knockabout\",",
    ] {
        assert!(html.contains(needle), "the page lacks {needle:?}");
    }
    assert!(!html.contains('\u{2014}'), "the page has an em dash");
    assert!(!html.to_lowercase().contains("lantern market"));
}
