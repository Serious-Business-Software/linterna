//! VP-41: a Mac release build carries the game's clips in the app's resources.

use build_apple::{Mac, Tools};
use builders::{Builder, conformance};
use std::sync::atomic::{AtomicU32, Ordering};

#[test]
fn the_build_script_copies_each_clip_into_the_app() {
    // The step under test is a shell script.
    if !cfg!(unix) {
        return;
    }
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "build-mac-videos-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let game = conformance::sample_game(&dir).unwrap();
    std::fs::create_dir_all(game.dir.join("videos")).unwrap();
    std::fs::write(game.dir.join("videos/a.ogv"), "clip").unwrap();
    let manifest = r#"{"images": {}, "videos": {"a": {"path": "a.ogv", "license": "CC0-1.0", "attribution": "x"}}}"#;
    std::fs::write(game.dir.join("assets.json"), manifest).unwrap();
    let mac = Mac::with_tools(Tools {
        mac: true,
        xcodebuild: "true".into(),
        xcodegen: "true".into(),
        ditto: "true".into(),
    });
    mac.prepare(&game, &game.release(false).unwrap()).unwrap();
    let script = std::fs::read_to_string(dir.join("mac/CoinRush/build-rust.sh")).unwrap();
    let videos = &script[script.find("# Videos").expect("a video section")..];
    let status = std::process::Command::new("sh")
        .args(["-euc", videos])
        .env("root", &dir)
        .env("TARGET_BUILD_DIR", &dir)
        .env(
            "UNLOCALIZED_RESOURCES_FOLDER_PATH",
            "Game.app/Contents/Resources",
        )
        .status()
        .unwrap();
    assert!(status.success());
    let copied = dir.join("Game.app/Contents/Resources/videos/a.ogv");
    assert_eq!(std::fs::read_to_string(copied).unwrap(), "clip");
    std::fs::remove_dir_all(dir).unwrap();
}
