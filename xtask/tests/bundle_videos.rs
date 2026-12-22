//! VP-36: a game's clips are packaged in the macOS app and the web bundle, and listed with its files.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use xtask::bundle::{Target, bundle_paths_in, write_mac_bundle};

fn root() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let root = std::env::temp_dir().join(format!(
        "bundle-videos-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let pong = root.join("crates/pong");
    std::fs::create_dir_all(pong.join("videos/cut")).unwrap();
    let manifest = r#"{"images": {}, "videos": {"a": {"path": "cut/a.ogv", "license": "CC0-1.0", "attribution": "x"}}}"#;
    std::fs::write(pong.join("assets.json"), manifest).unwrap();
    std::fs::write(pong.join("videos/cut/a.ogv"), "clip").unwrap();
    std::fs::write(root.join("binary"), "program").unwrap();
    root
}

#[test]
fn the_mac_app_carries_the_clips_in_its_resources() {
    let root = root();
    let app = write_mac_bundle(&root, "pong", &root.join("binary")).unwrap();
    let clip = app.join("Contents/Resources/videos/cut/a.ogv");
    assert_eq!(std::fs::read_to_string(&clip).unwrap(), "clip");
    let paths = bundle_paths_in(&root, "pong", Target::Mac).unwrap();
    let listed = Path::new("dist/mac/Pong.app/Contents/Resources/videos/cut/a.ogv");
    assert!(paths.iter().any(|p| p == listed), "{paths:?}");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_web_bundle_lists_the_clips() {
    let root = root();
    let paths = bundle_paths_in(&root, "pong", Target::Web).unwrap();
    let listed = Path::new("dist/web-bundle/pong/videos/cut/a.ogv");
    assert!(paths.iter().any(|p| p == listed), "{paths:?}");
    let plain = bundle_paths_in(&root, "lantern", Target::Web).unwrap();
    assert!(
        plain
            .iter()
            .all(|p| !p.to_string_lossy().contains("videos"))
    );
    std::fs::remove_dir_all(root).unwrap();
}
