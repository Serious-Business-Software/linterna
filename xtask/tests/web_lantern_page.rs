use xtask::web::lantern_page;

#[test]
fn the_lantern_page_has_play_watch_the_bot_the_hash_check_and_the_fallback() {
    let html = lantern_page();
    for needle in [
        "<canvas id=\"game\"",
        "Click to play",
        "Shift",
        "Space",
        ">Play<",
        "Watch the bot (checks the hash at tick 600)",
        "check the hash instantly",
        "State hash after 600 ticks",
        "start(\"game\", \"lantern\", 1, sets)",
        "'/bot=true'",
        "lantern_bot_hash(600)",
        "status()",
        "WebGPU or WebGL2",
        "./linterna_web.js",
    ] {
        assert!(html.contains(needle), "the page lacks {needle:?}");
    }
}

#[test]
fn the_lantern_page_shows_the_desktop_hash_the_native_test_pins() {
    let pinned = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../crates/web/tests/lantern.rs"
    ))
    .unwrap();
    let line = pinned
        .lines()
        .find(|l| l.contains("LANTERN_DESKTOP_HASH_AFTER_600_TICKS: &str"))
        .unwrap();
    let hash = line.split('"').nth(1).unwrap();
    assert_eq!(hash.len(), 16);
    assert!(lantern_page().contains(&format!("<code id=\"expected\">{hash}</code>")));
}
