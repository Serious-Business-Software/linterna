//! VP-38: the Gradle project stages the game's clips as APK assets and ignores the copies.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use devtools::android_gradle::write_project;

fn repo() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "android-videos-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let package = |name: &str, extra: &str| {
        let krate = dir.join("crates").join(name);
        std::fs::create_dir_all(krate.join("src")).unwrap();
        std::fs::write(krate.join("src/lib.rs"), "").unwrap();
        let manifest = format!(
            "[package]\nname = \"{name}\"\nversion = \"1.0.0\"\nedition = \"2024\"\n{extra}"
        );
        std::fs::write(krate.join("Cargo.toml"), manifest).unwrap();
    };
    package("tg_game", "\n[features]\nwindow = []\n");
    package("linterna", "");
    let workspace = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";
    std::fs::write(dir.join("Cargo.toml"), workspace).unwrap();
    let game = dir.join("crates/tg_game");
    std::fs::create_dir_all(game.join("videos/cut")).unwrap();
    std::fs::write(game.join("videos/cut/a.ogv"), "clip").unwrap();
    let manifest = r#"{"images": {}, "videos": {"a": {"path": "cut/a.ogv", "license": "CC0-1.0", "attribution": "x"}}}"#;
    std::fs::write(game.join("assets.json"), manifest).unwrap();
    dir
}

#[test]
fn clips_are_staged_as_assets_and_kept_current() {
    let root = repo();
    let dir = write_project(&root, "tg_game", None).unwrap();
    let assets = dir.join("app/src/main/assets/videos");
    assert_eq!(
        std::fs::read_to_string(assets.join("cut/a.ogv")).unwrap(),
        "clip"
    );
    let ignored = std::fs::read_to_string(dir.join(".gitignore")).unwrap();
    assert!(ignored.lines().any(|l| l == "app/src/main/assets/videos/"));
    std::fs::write(assets.join("gone.ogv"), "old").unwrap();
    write_project(&root, "tg_game", None).unwrap();
    assert!(
        !assets.join("gone.ogv").exists(),
        "a removed clip is not shipped"
    );
    std::fs::remove_dir_all(root).unwrap();
}
