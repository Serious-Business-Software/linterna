//! OP-10: the Pong page offers online play when it knows a relay: a Play online button, the relay's host, a name,
//! Host and Join with a code field, a status line fed by `online_status()`, the code in large letters while
//! waiting, and a refusal of a `ws://` relay on an `https` page.

use xtask::web::page;

#[test]
fn the_pong_page_hosts_and_joins_online_matches() {
    let html = page();
    for needle in [
        "id=\"online\"",
        "Play online",
        "params.get(\"relay\")",
        "\"ws://127.0.0.1:9300\"",
        "id=\"relay-host\"",
        "id=\"online-name\"",
        "id=\"host\"",
        "id=\"join-code\"",
        "id=\"join\"",
        "start_online(\"game\", \"pong\", relay, name, action, code)",
        "online_status()",
        "id=\"online-code\"",
        "s.phase === \"waiting\"",
        "s.phase === \"ended\"",
        "location.protocol === \"https:\"",
        "wss://",
        "hidden tab",
    ] {
        assert!(html.contains(needle), "the Pong page lacks {needle:?}");
    }
}

#[test]
fn the_online_button_shows_only_with_a_relay() {
    let html = page();
    assert!(
        html.contains("<button id=\"online\" type=\"button\" hidden>"),
        "Play online starts hidden"
    );
    assert!(
        html.contains("[\"localhost\", \"127.0.0.1\"].includes(location.hostname)"),
        "a local page gets the development relay by default"
    );
    for kept in [
        "id=\"play\"",
        "id=\"watch\"",
        "start(\"game\", \"pong\", 1, sets)",
    ] {
        assert!(html.contains(kept), "the offline modes stay: {kept:?}");
    }
}
