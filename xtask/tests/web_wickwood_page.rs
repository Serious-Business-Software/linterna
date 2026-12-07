use xtask::web::{wickwood_embed, wickwood_page, wickwood_script};

#[test]
fn the_wickwood_page_has_the_lede_the_play_button_the_controls_and_the_back_link() {
    let html = wickwood_page();
    for needle in [
        "<title>Wickwood, running in Linterna</title>",
        "<h1>Wickwood, running in Linterna</h1>",
        "six levels",
        "shrine",
        "MB to download",
        "href=\"/devlog/2026-12-07-day-eight/\"",
        "<canvas id=\"game\"",
        ">Play<",
        "<h2>Controls</h2>",
        "<kbd>Space</kbd>",
        "<kbd>Enter</kbd>",
        "<kbd>J</kbd>",
        "id=\"fallback\"",
        "src=\"play.js\"",
    ] {
        assert!(html.contains(needle), "the page lacks {needle:?}");
    }
    assert!(!html.contains('\u{2014}'), "the page has an em dash");
}

#[test]
fn the_wickwood_embed_is_only_the_canvas_and_the_play_button() {
    let html = wickwood_embed();
    for needle in [
        "<canvas id=\"game\"",
        ">Play Wickwood<",
        "id=\"fallback\"",
        "src=\"play.js\"",
        "noindex",
    ] {
        assert!(html.contains(needle), "the embed lacks {needle:?}");
    }
    for absent in ["<h1>", "Controls", "/devlog/"] {
        assert!(!html.contains(absent), "the embed has {absent:?}");
    }
}

#[test]
fn the_wickwood_script_loads_the_module_on_play_and_starts_wickwood() {
    let js = wickwood_script();
    for needle in [
        "from \"./linterna_web.js\"",
        "await init()",
        "start(\"game\", \"wickwood\", 1, [])",
        "addEventListener(\"click\", begin)",
        "WebGPU or WebGL2",
    ] {
        assert!(js.contains(needle), "the script lacks {needle:?}");
    }
}
