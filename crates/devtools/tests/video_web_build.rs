//! VP-43: a game's own web build copies its clips beside the page, from the game crate behind the web crate.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use devtools::web::copy_web_videos;

fn root() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let root = std::env::temp_dir().join(format!(
        "video-web-build-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let game = root.join("crates/my_game");
    std::fs::create_dir_all(game.join("videos")).unwrap();
    let manifest = r#"{"images": {}, "videos": {"a": {"path": "a.ogv", "license": "CC0-1.0", "attribution": "x"}}}"#;
    std::fs::write(game.join("assets.json"), manifest).unwrap();
    std::fs::write(game.join("videos/a.ogv"), "clip").unwrap();
    root
}

#[test]
fn the_web_crate_of_a_game_carries_its_clips() {
    let root = root();
    for package in ["my_game_web", "my_game"] {
        let out = root.join("dist").join(package);
        copy_web_videos(&root, package, &out).unwrap();
        let clip = std::fs::read_to_string(out.join("videos/a.ogv")).unwrap();
        assert_eq!(clip, "clip", "{package}");
    }
    let out = root.join("dist/web");
    copy_web_videos(&root, "web", &out).unwrap();
    assert!(!out.join("videos").exists());
    std::fs::remove_dir_all(root).unwrap();
}
