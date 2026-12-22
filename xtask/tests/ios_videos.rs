//! VP-37: the generated Xcode project's build script packages the game's clips in the app.

use std::sync::atomic::{AtomicU32, Ordering};

use devtools::ios_xcode::XcodeProject;

#[test]
fn the_build_script_copies_each_clip_into_the_app() {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "ios-videos-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let clips = dir.join("crates/game/videos/cut");
    std::fs::create_dir_all(&clips).unwrap();
    std::fs::write(clips.join("it's $HOME.ogv"), "clip").unwrap();
    let script = XcodeProject::new("game", "../..")
        .with_videos(vec!["cut/it's $HOME.ogv".into()])
        .build_script();
    let start = script.find("# Videos").expect("a video section");
    let status = std::process::Command::new("sh")
        .args(["-euc", &script[start..]])
        .env("root", &dir)
        .env("TARGET_BUILD_DIR", &dir)
        .env("CONTENTS_FOLDER_PATH", "Game.app")
        .status()
        .unwrap();
    assert!(status.success());
    let copied = dir.join("Game.app/videos/cut/it's $HOME.ogv");
    assert_eq!(std::fs::read_to_string(copied).unwrap(), "clip");
    let plain = XcodeProject::new("game", "../..").build_script();
    assert!(!plain.contains("videos"));
    std::fs::remove_dir_all(dir).unwrap();
}
