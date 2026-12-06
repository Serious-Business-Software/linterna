use xtask::web::{check_bindgen_version, locked_version, page};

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
