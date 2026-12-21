//! `cargo xtask web <game> --test-store` builds a page whose shop is the pretend store, and nothing given to players
//! can hold it: the release command looks for the store's banner in the module it is about to pack.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use xtask::web::{PRETEND_STORE_BANNER, game_features, refuse_pretend_store};

/// A built folder whose module holds `bytes`.
fn built(bytes: &[u8]) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("linterna-web-test-store-{}-{n}", std::process::id());
    let dir = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("linterna_web_bg.wasm"), bytes).unwrap();
    dir
}

#[test]
fn only_the_flag_turns_the_pretend_store_on() {
    assert_eq!(game_features("pong", false), ["pong"]);
    assert_eq!(game_features("pong", true), ["pong", "test-store"]);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates/web/Cargo.toml");
    let manifest = std::fs::read_to_string(manifest).unwrap();
    let feature = |name: &str| {
        let line = manifest
            .lines()
            .find(|l| l.starts_with(&format!("{name} = [")));
        line.unwrap_or_else(|| panic!("no feature {name}"))
    };
    assert_eq!(feature("test-store"), "test-store = [\"store/test-store\"]");
    assert!(!feature("default").contains("test-store"));
}

#[test]
fn the_release_command_refuses_a_module_with_the_pretend_store() {
    let mut module = b"\0asm rest of the module ".to_vec();
    let clean = built(&module);
    refuse_pretend_store(&clean).unwrap();
    module.extend(PRETEND_STORE_BANNER.as_bytes());
    module.extend(b" and more");
    let pretend = built(&module);
    let refused = refuse_pretend_store(&pretend).unwrap_err().to_string();
    assert!(refused.contains("--test-store"), "{refused}");
    for dir in [clean, pretend] {
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn the_player_shows_the_banner_the_release_command_looks_for() {
    let player = Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates/web/src/services.rs");
    let source = std::fs::read_to_string(player).unwrap();
    assert!(source.contains(&format!("\"{PRETEND_STORE_BANNER}\"")));
}
