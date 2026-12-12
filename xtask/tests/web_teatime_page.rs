//! Teatime's web pages: the full page with the keys and a captions switch, the bare embed for the devlog, and the
//! shared script that starts the module as "teatime" with captions on.

use xtask::web::{game, teatime_embed, teatime_page, teatime_script};

#[test]
fn the_page_has_the_canvas_the_keys_and_the_captions_switch() {
    let html = teatime_page();
    for needle in [
        "<title>Teatime, running in Linterna</title>",
        "<h1>Teatime, running in Linterna</h1>",
        "<canvas id=\"game\"",
        ">Play<",
        "<h2>Controls</h2>",
        "<kbd>A</kbd>",
        "<kbd>D</kbd>",
        "<kbd>Enter</kbd>",
        "<kbd>Space</kbd>",
        "<kbd>F3</kbd>",
        "id=\"captions\" type=\"checkbox\" checked",
        "id=\"fallback\"",
        "src=\"play.js\"",
    ] {
        assert!(html.contains(needle), "the page lacks {needle:?}");
    }
    assert!(!html.contains('\u{2014}'), "the page has an em dash");
    assert!(!html.to_lowercase().contains("lantern"));
}

#[test]
fn the_embed_is_the_canvas_and_play_alone() {
    let html = teatime_embed();
    for needle in [
        "<canvas id=\"game\"",
        "id=\"play\"",
        "id=\"fallback\"",
        "src=\"play.js\"",
    ] {
        assert!(html.contains(needle), "the embed lacks {needle:?}");
    }
    assert!(!html.contains("<h1>") && !html.contains("id=\"captions\""));
    assert!(!html.to_lowercase().contains("wickwood"));
}

#[test]
fn the_script_starts_teatime_with_captions_on() {
    let js = teatime_script();
    assert!(js.contains("start(\"game\", \"teatime\","));
    assert!(js.contains("set_captions("));
    let files: Vec<&str> = game("teatime").unwrap().files.iter().map(|f| f.0).collect();
    assert_eq!(files, ["index.html", "embed.html", "play.js"]);
}
