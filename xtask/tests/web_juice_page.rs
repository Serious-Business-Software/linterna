//! Juice lab's web page: the canvas behind a Play button, every key it uses, and the module started as "juice".

use xtask::web::juice_page;

#[test]
fn the_juice_page_has_the_canvas_the_play_button_and_every_key() {
    let html = juice_page();
    for needle in [
        "<title>Juice lab, running in Linterna</title>",
        "<h1>Juice lab, running in Linterna</h1>",
        "<canvas id=\"game\"",
        ">Play<",
        "<h2>Controls</h2>",
        "<kbd>Space</kbd>",
        "<kbd>J</kbd>",
        "<kbd>Enter</kbd>",
        "<kbd>R</kbd>",
        "<kbd>1</kbd> Hit stop",
        "<kbd>7</kbd> bloom",
        "<kbd>0</kbd>",
        "id=\"fallback\"",
        "start(\"game\", \"juice\", 1, [])",
    ] {
        assert!(html.contains(needle), "the page lacks {needle:?}");
    }
    assert!(!html.contains('\u{2014}'), "the page has an em dash");
}
