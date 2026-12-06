use xtask::web::{lantern_page, page};

#[test]
fn both_pages_say_the_game_waits_for_a_click_and_show_the_end_from_status() {
    for html in [page(), lantern_page()] {
        for needle in [
            "Click to play",
            "The game is paused until you do.",
            "<div id=\"ended\" class=\"overlay\" hidden>",
            "JSON.parse(status()).ended",
            "$(\"game\").addEventListener(\"focus\"",
            "Press Space to",
        ] {
            assert!(html.contains(needle), "a page lacks {needle:?}");
        }
    }
}

#[test]
fn the_lantern_page_says_how_the_run_ended() {
    let html = lantern_page();
    for needle in [
        "ended.kind === \"caught\"",
        "A wanderer caught you. Press Space to try again.",
        "You escaped in ${(ended.tick / 60).toFixed(1)} seconds. Press Space to play again.",
    ] {
        assert!(html.contains(needle), "the Lantern page lacks {needle:?}");
    }
}

#[test]
fn the_pong_page_says_who_won() {
    let html = page();
    for needle in ["You win.", "The computer wins."] {
        assert!(html.contains(needle), "the Pong page lacks {needle:?}");
    }
}
