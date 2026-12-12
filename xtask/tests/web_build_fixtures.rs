//! The engine's browser build with its fixture games (games split plan, section 3): the locked wasm-bindgen version,
//! the tool check and install arguments, the Pong page and its pinned hash, and, for Pong, Lantern and the
//! playground, a one-dependency feature that builds alone. It checks what is contained, so it holds whichever
//! showcase games are still built.

use xtask::web::{
    GAMES, bindgen_install_args, cargo_args, check_bindgen_version, game, locked_version, page,
};

const LOCK: &str = "[[package]]\nname = \"wasm-bindgen\"\nversion = \"0.2.130\"\nsource = \"registry+x\"\n\n[[package]]\nname = \"wasm-bindgen-futures\"\nversion = \"0.4.80\"\n";

#[test]
fn the_locked_version_is_read_from_the_lock_file() {
    assert_eq!(
        locked_version(LOCK, "wasm-bindgen").as_deref(),
        Some("0.2.130")
    );
    assert_eq!(
        locked_version(LOCK, "wasm-bindgen-futures").as_deref(),
        Some("0.4.80")
    );
    assert_eq!(locked_version(LOCK, "nope"), None);
}

#[test]
fn a_mismatched_wasm_bindgen_tool_is_rejected_with_the_install_command() {
    assert!(check_bindgen_version("wasm-bindgen 0.2.130\n", "0.2.130").is_ok());
    let e = check_bindgen_version("wasm-bindgen 0.2.99\n", "0.2.130")
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("0.2.99")
            && e.contains("cargo install wasm-bindgen-cli --locked --version 0.2.130"),
        "{e}"
    );
    assert!(check_bindgen_version("", "0.2.130").is_err());
}

#[test]
fn the_page_has_the_canvas_the_overlay_the_hints_the_demo_and_the_fallback() {
    let html = page();
    for needle in [
        "<canvas id=\"game\"",
        "Click to play",
        "W and S",
        "Up and Down",
        "Play against the computer",
        "Watch two computers (checks the hash at tick 3600)",
        "check the hash instantly",
        "State hash after 3600 ticks",
        "start(\"game\", \"pong\", 1, sets)",
        "status()",
        "WebGPU or WebGL2",
        "./linterna_web.js",
    ] {
        assert!(html.contains(needle), "the page lacks {needle:?}");
    }
}

#[test]
fn the_page_shows_the_same_desktop_hash_the_native_test_pins() {
    let pinned = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../crates/web/tests/hash.rs"
    ))
    .unwrap();
    let line = pinned
        .lines()
        .find(|l| l.contains("DESKTOP_HASH_AFTER_3600_TICKS: &str"))
        .unwrap();
    let hash = line.split('"').nth(1).unwrap();
    assert_eq!(hash.len(), 16);
    assert!(page().contains(&format!("<code id=\"expected\">{hash}</code>")));
}

/// The `[features]` table of the `web` crate's manifest, as each key and the names in its list.
fn web_features() -> Vec<(String, Vec<String>)> {
    let manifest = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../crates/web/Cargo.toml"
    ))
    .unwrap();
    let table = manifest.split("[features]").nth(1).unwrap();
    let table = table.split("\n[").next().unwrap();
    table
        .lines()
        .filter_map(|line| {
            let (key, list) = line.split_once(" = ")?;
            let names = list
                .trim_matches(['[', ']'])
                .split(',')
                .map(|n| n.trim().trim_matches('"').to_string())
                .filter(|n| !n.is_empty())
                .collect();
            Some((key.trim().to_string(), names))
        })
        .collect()
}

#[test]
fn each_fixture_game_builds_a_module_with_only_its_own_code() {
    let features = web_features();
    let default = &features.iter().find(|(k, _)| k == "default").unwrap().1;
    let names: Vec<&str> = GAMES.iter().map(|g| g.name).collect();
    for name in ["pong", "lantern", "playground"] {
        assert!(
            names.contains(&name),
            "{name} is not a browser game: {names:?}"
        );
        assert!(
            default.iter().any(|d| d == name),
            "the default build has {name}"
        );
        let (_, deps) = features.iter().find(|(k, _)| k == name).unwrap();
        assert!(
            deps.len() == 1 && deps[0].starts_with("dep:"),
            "{name}: {deps:?}"
        );
        let args = cargo_args(Some(name)).join(" ");
        assert!(
            args.ends_with(&format!("--no-default-features --features {name}")),
            "{args}"
        );
        assert_eq!(game(name).unwrap().name, name);
    }
    let all = cargo_args(None).join(" ");
    assert!(!all.contains("--features") && all.contains("-p web") && all.contains("cdylib"));
    let e = game("tetris").unwrap_err().to_string();
    assert!(e.contains("tetris") && e.contains("pong"), "{e}");
}

#[test]
fn a_missing_or_mismatched_wasm_bindgen_is_installed_at_the_locked_version() {
    let install = Some(
        [
            "install",
            "wasm-bindgen-cli",
            "--locked",
            "--version",
            "0.2.130",
        ]
        .map(String::from)
        .to_vec(),
    );
    assert_eq!(bindgen_install_args(None, "0.2.130"), install, "missing");
    assert_eq!(
        bindgen_install_args(Some("wasm-bindgen 0.2.99\n"), "0.2.130"),
        install,
        "another version"
    );
    assert_eq!(
        bindgen_install_args(Some(""), "0.2.130"),
        install,
        "no version"
    );
    assert_eq!(
        bindgen_install_args(Some("wasm-bindgen 0.2.130\n"), "0.2.130"),
        None
    );
}
