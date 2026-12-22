//! VP-40: a game whose crate is the repository root has its clips found and packaged like one under `crates/`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use devtools::assets::{copy_videos, video_files};

fn root(package: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let root = std::env::temp_dir().join(format!(
        "video-root-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(root.join("videos")).unwrap();
    let cargo =
        format!("[package]\nname = \"{package}\"\n\n[dependencies]\nname = \"not_the_package\"\n");
    std::fs::write(root.join("Cargo.toml"), cargo).unwrap();
    let manifest = r#"{"images": {}, "videos": {"a": {"path": "a.ogv", "license": "CC0-1.0", "attribution": "x"}}}"#;
    std::fs::write(root.join("assets.json"), manifest).unwrap();
    std::fs::write(root.join("videos/a.ogv"), "clip").unwrap();
    root
}

#[test]
fn the_root_package_is_packaged() {
    let root = root("my_game");
    assert_eq!(
        video_files(&root, "my_game").unwrap(),
        [root.join("videos/a.ogv")]
    );
    let out = root.join("out");
    copy_videos(&root, "my_game", &out).unwrap();
    assert_eq!(std::fs::read_to_string(out.join("a.ogv")).unwrap(), "clip");
    for other in ["another_game", "not_the_package"] {
        assert!(video_files(&root, other).unwrap().is_empty(), "{other}");
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_xcode_script_copies_from_the_root_package() {
    let script = devtools::ios_xcode::XcodeProject::new("my_game", "../..")
        .with_video_dir("videos".into())
        .with_videos(vec!["a.ogv".into()])
        .build_script();
    assert!(script.contains("\"$root\"/'videos/a.ogv'"), "{script}");
}
