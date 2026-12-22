//! `cargo xtask release` never packs a browser build whose shop is the pretend store.

use build_web::finish_site;
use builders::{GameInfo, conformance};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

fn scratch() -> PathBuf {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("build-web-store-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A folder named `name` whose built module holds `bytes`.
fn site(root: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let site = root.join(name);
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("linterna_web_bg.wasm"), bytes).unwrap();
    site
}

#[test]
fn a_release_with_the_pretend_store_is_refused() {
    let root = scratch();
    conformance::sample_game(&root).unwrap();
    let game = GameInfo::load(&root, "coin_rush").unwrap();
    let release = game.release(false).unwrap();
    let page = root.join("page");
    std::fs::create_dir_all(&page).unwrap();
    std::fs::write(page.join("index.html"), "<p>").unwrap();

    let clean = site(&root, "clean", b"\0asm a game");
    finish_site(&page, &clean, &release).unwrap();
    assert!(clean.join("index.html").is_file());
    assert!(clean.join("version.json").is_file());

    let mut module = b"\0asm a game ".to_vec();
    module.extend(devtools::web::PRETEND_STORE_BANNER.as_bytes());
    let pretend = site(&root, "pretend", &module);
    let refused = finish_site(&page, &pretend, &release).unwrap_err();
    assert!(refused.to_string().contains("--test-store"), "{refused}");
    assert!(!pretend.join("version.json").exists());
    let _ = std::fs::remove_dir_all(&root);
}
