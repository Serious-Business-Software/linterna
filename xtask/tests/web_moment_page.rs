//! The Pong page opens moment links and copies a link to the moment it shows (ML-5).

use xtask::web::page;

#[test]
fn the_pong_page_opens_and_copies_moments() {
    let html = page();
    for needle in [
        "location.hash.startsWith(\"#moment=\")",
        "moment_file(fragment)",
        "start_moment(\"game\", \"pong\", fragment, file)",
        "Copy link to this moment",
        "request_moment_link()",
        "take_moment_link()",
        "set_paused(!JSON.parse(status()).paused)",
        "s.verdict === \"valid\"",
    ] {
        assert!(html.contains(needle), "the Pong page lacks {needle:?}");
    }
}
