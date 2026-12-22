//! VP-38: a packaged clip is copied into writable storage once, and again when its content changes.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use game::video::{ClipMeta, VideoBus, VideoId};
use runtime::video::stage_clip;

const fn clip(sha256: &'static str) -> ClipMeta {
    ClipMeta {
        id: VideoId(0),
        name: "a",
        file: "cut/a.ogv",
        width: 320,
        height: 180,
        fps_num: 24,
        fps_den: 1,
        frames: 1,
        audio_rate: 0,
        audio_channels: 0,
        audio_frames: 0,
        bus: VideoBus::Music,
        volume: 255,
        captions: &[],
        license: "CC0-1.0",
        attribution: "x",
        sha256,
        bytes: 4,
    }
}

fn dir() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    std::env::temp_dir().join(format!(
        "video-stage-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

#[test]
fn a_clip_is_copied_once_per_content() {
    let dir = dir();
    let mut copies = Vec::new();
    let mut stage = |hash: &'static str, data: &str| {
        stage_clip(&dir, &clip(hash), |name: &str, to: &Path| {
            copies.push(name.to_string());
            std::fs::write(to, data)
        })
        .map(|root| std::fs::read_to_string(root.join("cut/a.ogv")).unwrap())
    };
    assert_eq!(stage("one", "old!").unwrap(), "old!");
    assert_eq!(stage("one", "none").unwrap(), "old!");
    assert_eq!(stage("two", "new!").unwrap(), "new!");
    assert_eq!(copies, ["videos/cut/a.ogv", "videos/cut/a.ogv"]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_failed_copy_leaves_nothing_to_play() {
    let dir = dir();
    let failed = stage_clip(&dir, &clip("one"), |_, to: &Path| {
        std::fs::write(to, "ha")?;
        Err(std::io::Error::other("no space"))
    });
    assert!(failed.unwrap_err().to_string().contains("no space"));
    assert!(!dir.join("cut/a.ogv").exists());
    let again = stage_clip(&dir, &clip("one"), |_, to: &Path| {
        std::fs::write(to, "full")
    });
    assert!(again.is_ok());
    std::fs::remove_dir_all(dir).unwrap();
}
