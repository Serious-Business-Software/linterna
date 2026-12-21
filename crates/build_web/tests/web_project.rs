//! The web builder: it conforms, says what a game still needs for the browser, and leaves a game that has a web crate of
//! its own to that crate.

use build_web::Web;
use builders::{Builder, GameInfo, conformance};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

fn game() -> GameInfo {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let dir: PathBuf = std::env::temp_dir().join(format!("build-web-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let game = conformance::sample_game(&dir).unwrap();
    std::fs::write(game.dir.join("coin_rush.json"), "{}").unwrap();
    let manifest = game.dir.join("Cargo.toml");
    let mut text = std::fs::read_to_string(&manifest).unwrap();
    text += "\n[features]\nwindow = []\n\n[package.metadata.linterna]\n";
    text += "\n[dependencies]\nlinterna = { path = \"../linterna\" }\n";
    std::fs::write(&manifest, text).unwrap();
    GameInfo::load(&dir, "coin_rush").unwrap()
}

#[test]
fn the_web_builder_conforms() {
    let game = game();
    conformance::check(&Web, &game).unwrap();
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn a_game_with_its_own_web_crate_gets_no_wrapper() {
    let game = game();
    let own = game.root.join("crates/coin_rush_web");
    std::fs::create_dir_all(own.join("src")).unwrap();
    std::fs::write(own.join("src/lib.rs"), "").unwrap();
    std::fs::write(
        own.join("Cargo.toml"),
        "[package]\nname = \"coin_rush_web\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    let release = game.release(false).unwrap();
    let needs = Web.needs(&game, &release);
    assert!(
        needs.iter().any(|n| n.what.contains("web/index.html")),
        "{needs:?}"
    );
    std::fs::create_dir_all(own.join("web")).unwrap();
    std::fs::write(own.join("web/index.html"), "<p>").unwrap();
    let needs = Web.needs(&game, &release);
    assert!(!needs.iter().any(|n| n.what.contains("index.html")));
    Web.prepare(&game, &release).unwrap();
    assert!(!game.root.join("web").exists());
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn a_game_without_its_config_file_is_told_which_one() {
    let game = game();
    std::fs::remove_file(game.dir.join("coin_rush.json")).unwrap();
    let needs = Web.needs(&game, &game.release(false).unwrap());
    assert!(
        needs.iter().any(|n| n.what.contains("coin_rush.json")),
        "{needs:?}"
    );
    let _ = std::fs::remove_dir_all(&game.root);
}
