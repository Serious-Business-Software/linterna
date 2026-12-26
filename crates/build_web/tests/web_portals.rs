//! `web_portal = "poki"` and `"crazygames"`: what goes into the page, and, where Node.js is installed, what the script
//! tells each site as the player's events come in.

use build_web::Web;
use build_web::package::{apply_portal, package_site};
use builders::{Builder, GameInfo, Release, conformance};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

const PAGE: &str = "<!doctype html><html><head><title>Game</title></head><body></body></html>";

fn temp_dir(label: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("build-web-portals-{label}-{pid}-{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// The page after `apply_portal`.
fn page_for(portal: &str, html: &str) -> String {
    let site = temp_dir(portal);
    fs::write(site.join("index.html"), html).unwrap();
    apply_portal(&site, portal).unwrap();
    let once = fs::read_to_string(site.join("index.html")).unwrap();
    apply_portal(&site, portal).unwrap();
    let twice = fs::read_to_string(site.join("index.html")).unwrap();
    assert_eq!(once, twice, "a second pass must change nothing");
    let _ = fs::remove_dir_all(&site);
    once
}

#[test]
fn the_script_goes_in_the_head_and_never_holds_the_page_up() {
    for (portal, sdk) in [
        ("poki", "https://game-cdn.poki.com/scripts/v2/poki-sdk.js"),
        (
            "crazygames",
            "https://sdk.crazygames.com/crazygames-sdk-v3.js",
        ),
    ] {
        let page = page_for(portal, PAGE);
        assert!(page.contains(sdk), "{portal}");
        assert!(page.find("<script>").unwrap() < page.find("</head>").unwrap());
        // A script tag of the site's would stop the page until it has loaded or failed.
        assert!(!page.contains("<script src="), "{portal}");
        assert!(!page.contains("{SITE}"), "{portal}");
        assert!(page_for(portal, "<canvas></canvas>").ends_with("<canvas></canvas>"));
        let short = page_for(portal, "<!DOCTYPE html>\n<canvas></canvas>");
        assert!(short.starts_with("<!DOCTYPE html>"), "{short}");
    }
    assert_eq!(page_for("itch", PAGE), PAGE, "itch.io needs nothing");
}

#[test]
fn a_portal_with_no_working_hooks_is_refused() {
    let site = temp_dir("refused");
    fs::write(site.join("index.html"), PAGE).unwrap();
    for portal in ["discord", "steam", ""] {
        assert!(apply_portal(&site, portal).is_err(), "{portal:?}");
    }
    let _ = fs::remove_dir_all(&site);
}

#[test]
fn a_release_puts_the_hooks_in_the_archive() {
    let dir = temp_dir("release");
    let game = conformance::sample_game(&dir).unwrap();
    fs::write(game.dir.join("coin_rush.json"), "{}").unwrap();
    let manifest = game.dir.join("Cargo.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    let setting = "\n[package.metadata.linterna]\nweb_portal = \"poki\"\nweb_precompress = true\n";
    let engine = "\n[dependencies]\nlinterna = { path = \"../linterna\" }\n";
    fs::write(&manifest, text + setting + engine).unwrap();
    let game = GameInfo::load(&dir, "coin_rush").unwrap();
    conformance::check(&Web, &game).unwrap();
    assert_eq!(Web.platform(), "web");

    let (out, site) = (dir.join("out"), dir.join("out/site"));
    fs::create_dir_all(&site).unwrap();
    fs::write(site.join("index.html"), PAGE).unwrap();
    let release = Release {
        version: "1.2.3".into(),
        build: 7,
        signed: false,
    };
    let artifacts = package_site(&game, &release, &site, &out).unwrap();
    assert_eq!(
        artifacts[1].path,
        PathBuf::from("CoinRush-1.2.3-7-web-poki.zip")
    );
    let page = fs::read_to_string(site.join("index.html")).unwrap();
    assert!(page.contains("poki-sdk.js"));
    // The compressed copy is of the page with the hooks, not the one before.
    let gz = fs::read(site.join("index.html.gz")).unwrap();
    let inflated = miniz_oxide::inflate::decompress_to_vec(&gz[10..gz.len() - 8]).unwrap();
    assert_eq!(inflated, page.as_bytes());
    let _ = fs::remove_dir_all(&dir);
}

/// Runs the page's script in a pretend browser. `begin(sdk)` starts it anew with the site's script loading as the
/// pretend `sdk`, or blocked when that is null; `calls` is everything the site heard.
const HARNESS: &str = r#"
const assert = require("node:assert");
const code = require("node:fs").readFileSync(process.argv[2], "utf8");
const settle = () => new Promise((done) => setTimeout(done, 0));
let calls, win, tag;
const note = (name, fails) => () => { calls.push(name); if (fails) throw new Error(name); };
const begin = () => {
  calls = [];
  win = new EventTarget();
  const document = { createElement: () => ({}), head: { append: (s) => { tag = s; } } };
  new Function("window", "document", code)(win, document);
  assert.strictEqual(tag.async, true);
};
const hear = (name) => win.dispatchEvent(new Event("linterna:" + name));
const poki = (init, fails) => { win.PokiSDK = { init: () => { calls.push("init"); return init(); },
  gameLoadingFinished: note("loaded", fails), gameplayStart: note("start", fails), gameplayStop: note("stop", fails) }; };
const crazy = (environment, init) => { win.CrazyGames = { SDK: { environment, init: () => { calls.push("init"); return init(); },
  game: { loadingStart: note("loading"), loadingStop: note("loaded"), gameplayStart: note("start"), gameplayStop: note("stop") } } }; };
const fine = () => Promise.resolve(), broken = () => Promise.reject(new Error("blocked"));
process.on("unhandledRejection", (e) => { console.error(e); process.exit(1); });
const load = async () => { tag.onload(); await settle(); };
"#;

fn run_in_node(portal: &str, script: &str) {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipped: Node.js is not installed");
        return;
    }
    let page = page_for(portal, PAGE);
    let code = page.split("<script>").nth(1).unwrap();
    let code = code.split("</script>").next().unwrap();
    let dir = temp_dir("node");
    fs::write(dir.join("portal.js"), code).unwrap();
    let test = format!("{HARNESS}\n(async () => {{\n{script}\n}})();\n");
    fs::write(dir.join("test.cjs"), test).unwrap();
    let output = Command::new("node")
        .args([dir.join("test.cjs"), dir.join("portal.js")])
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{portal}: {errors}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn poki_hears_loading_play_and_every_stop() {
    run_in_node(
        "poki",
        r#"
        begin(); poki(fine);
        await load();
        assert.deepStrictEqual(calls, ["init"]);
        for (const e of ["loaded", "playing", "paused", "playing", "away", "paused", "playing"]) hear(e);
        assert.deepStrictEqual(calls, ["init", "loaded", "start", "stop", "start", "stop", "start"]);

        // The game was playing before the site's script had loaded: the site hears how things are, in order.
        begin();
        for (const e of ["loaded", "playing", "paused", "playing"]) hear(e);
        poki(fine);
        await load();
        assert.deepStrictEqual(calls, ["init", "loaded", "start"]);

        // Poki asks for the game to go on when its script cannot start.
        begin(); poki(broken);
        await load();
        hear("loaded"); hear("playing");
        assert.deepStrictEqual(calls, ["init", "loaded", "start"]);

        // Nothing the site throws reaches the player's event.
        begin(); poki(fine, true);
        await load();
        hear("loaded"); hear("playing"); hear("paused");
        assert.deepStrictEqual(calls, ["init", "loaded", "start", "stop"]);
        "#,
    );
}

#[test]
fn crazygames_hears_play_but_not_a_player_who_looks_away() {
    run_in_node(
        "crazygames",
        r#"
        begin(); crazy("crazygames", fine);
        await load();
        for (const e of ["loaded", "playing", "away", "playing", "paused", "playing"]) hear(e);
        assert.deepStrictEqual(calls, ["init", "loading", "loaded", "start", "stop", "start"]);

        // On another site every call would throw, so none is made.
        for (const [where, init] of [["disabled", fine], ["crazygames", broken]]) {
          begin(); crazy(where, init);
          await load();
          for (const e of ["loaded", "playing", "paused"]) hear(e);
          assert.deepStrictEqual(calls, ["init"]);
        }
        "#,
    );
}

#[test]
fn a_blocked_or_empty_site_script_changes_nothing() {
    for portal in ["poki", "crazygames"] {
        run_in_node(
            portal,
            r#"
            // Blocked: it never loads.
            begin();
            for (const e of ["loaded", "playing", "away", "paused"]) hear(e);
            tag.onerror?.();
            // Replaced by an empty one, as some blockers do.
            begin();
            await load();
            for (const e of ["loaded", "playing", "away", "paused"]) hear(e);
            assert.deepStrictEqual(calls, []);
            "#,
        );
    }
}
