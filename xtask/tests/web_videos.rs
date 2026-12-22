//! VP-35: the video demo has a browser page, and its clips are copied beside it and into its bundle.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use xtask::bundle::stage_web_bundle;
use xtask::web::{game, game_features, write_videos};

const CLIP: &str = "videos/intro.ogv";

fn root() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let root = std::env::temp_dir().join(format!(
        "web-videos-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let samples = root.join("crates/samples");
    std::fs::create_dir_all(samples.join("videos")).unwrap();
    let real = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../crates/samples");
    for file in ["assets.json", CLIP] {
        std::fs::copy(real.join(file), samples.join(file)).unwrap();
    }
    root
}

#[test]
fn the_video_demo_is_a_browser_game() {
    let demo = game("video_demo").unwrap();
    let (name, page) = demo.files[0];
    assert_eq!(name, "index.html");
    assert!(page.contains("start(\"game\", \"video_demo\", 1, [])"));
    assert!(page.contains("set_captions(true)"));
    assert_eq!(game_features(demo.name, false), ["video_demo"]);
}

#[test]
fn clips_are_copied_beside_the_page_and_into_the_bundle() {
    let root = root();
    let out = root.join("dist/web/video_demo");
    write_videos(&root, "video_demo", &out).unwrap();
    let clip = std::fs::read(root.join("crates/samples").join(CLIP)).unwrap();
    assert_eq!(std::fs::read(out.join(CLIP)).unwrap(), clip);
    for (file, text) in game("video_demo").unwrap().files {
        std::fs::write(out.join(file), text).unwrap();
    }
    for file in ["linterna_web.js", "linterna_web_bg.wasm"] {
        std::fs::write(out.join(file), "module").unwrap();
    }
    let bundle = stage_web_bundle(&root, "video_demo").unwrap();
    assert_eq!(std::fs::read(bundle.join(CLIP)).unwrap(), clip);
    write_videos(&root, "pong", &root.join("dist/web/pong")).unwrap();
    assert!(!root.join("dist/web/pong/videos").exists());
    std::fs::remove_dir_all(root).unwrap();
}
