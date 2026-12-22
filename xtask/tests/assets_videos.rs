//! VP-29: the `videos` entries of `assets.json`: what is accepted, what is refused, and what is read from the clips.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use xtask::assets::{VideoBusSpec, probe_videos, read_manifest, video_files};

const CLIP: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../crates/samples/videos/intro.ogv"
);

fn temp_root() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("xtask-videos-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("crates/tv/videos/more")).unwrap();
    std::fs::copy(CLIP, dir.join("crates/tv/videos/intro.ogv")).unwrap();
    std::fs::copy(CLIP, dir.join("crates/tv/videos/more/end.ogv")).unwrap();
    dir
}

fn manifest(videos: &str) -> String {
    format!(r#"{{"images": {{}}, "videos": {{{videos}}}}}"#)
}

fn entry(name: &str, rest: &str) -> String {
    format!(r#""{name}": {{"license": "CC0-1.0", {rest}}}"#)
}

fn probe(root: &Path, videos: &str) -> anyhow::Result<Vec<xtask::assets::Video>> {
    let manifest = read_manifest(&manifest(videos))?;
    probe_videos(&root.join("crates/tv"), &manifest.videos)
}

#[test]
fn entries_are_probed_in_name_order() {
    let root = temp_root();
    let videos = [
        entry(
            "outro",
            r#""path": "more/end.ogv", "bus": "sfx", "volume": 7"#,
        ),
        entry("intro", r#""path": "intro.ogv", "attribution": "us""#),
    ]
    .join(",");
    let found = probe(&root, &videos).unwrap();
    let names: Vec<&str> = found.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["intro", "outro"]);
    let intro = &found[0];
    assert_eq!((intro.probe.width, intro.probe.height), (320, 180));
    assert_eq!((intro.probe.frames, intro.probe.audio_frames), (48, 96_000));
    assert_eq!(intro.probe.bytes, 25_476);
    assert_eq!(intro.probe.sha256.len(), 64);
    assert_eq!(
        (intro.spec.bus, intro.spec.volume),
        (VideoBusSpec::Music, 255)
    );
    assert_eq!(
        (found[1].spec.bus, found[1].spec.volume),
        (VideoBusSpec::Sfx, 7)
    );
    assert!(intro.cues.is_empty());
    let files = video_files(&root, "tv").unwrap();
    let videos = root.join("crates/tv/videos");
    assert_eq!(files, Vec::<PathBuf>::new(), "no assets.json yet");
    let text = manifest(&entry("intro", r#""path": "intro.ogv""#));
    std::fs::write(root.join("crates/tv/assets.json"), text).unwrap();
    assert_eq!(
        video_files(&root, "tv").unwrap(),
        [videos.join("intro.ogv")]
    );
}

#[test]
fn bad_entries_are_refused_with_the_reason() {
    let root = temp_root();
    let path = r#""path": "intro.ogv""#;
    let big = std::fs::File::create(root.join("crates/tv/videos/big.ogv")).unwrap();
    big.set_len((256 << 20) + 1).unwrap();
    for (videos, why) in [
        (entry("a", r#""path": "big.ogv""#), "over"),
        (entry("videos", path), "videos"),
        (entry("Intro", path), "lowercase"),
        (entry("a", r#""path": "/intro.ogv""#), "relative"),
        (entry("a", r#""path": "../videos/intro.ogv""#), "relative"),
        (entry("a", r#""path": "intro.mp4""#), ".ogv"),
        (entry("a", r#""path": "none.ogv""#), "none.ogv"),
        (
            entry("a", r#""path": "intro.ogv", "bus": "voice""#),
            "voice",
        ),
        (entry("a", r#""path": "intro.ogv", "volume": 256"#), "256"),
        (
            entry("a", r#""path": "intro.ogv", "captions": "../x.json""#),
            "relative",
        ),
        (
            entry("a", r#""path": "intro.ogv", "captions": "x.txt""#),
            ".json",
        ),
        (entry("a", r#""path": "intro.ogv", "extra": 1"#), "extra"),
        (
            r#""a": {"path": "intro.ogv", "license": ""}"#.to_string(),
            "license",
        ),
        (format!("{},{}", entry("a", path), entry("b", path)), "same"),
    ] {
        let error = format!("{:#}", probe(&root, &videos).unwrap_err());
        assert!(error.contains(why), "{videos}: {error}");
    }
}

#[test]
fn captions_are_converted_to_frames_and_checked() {
    let root = temp_root();
    let video = entry("a", r#""path": "intro.ogv", "captions": "a.json""#);
    let cues = |cues: &str| {
        let text = format!(r#"{{"cues": [{cues}]}}"#);
        std::fs::write(root.join("crates/tv/videos/a.json"), text).unwrap();
        probe(&root, &video)
    };
    let found = cues(concat!(
        r#"{"from": "1.5", "to": 2, "text": "late"},"#,
        r#"{"from_frame": 0, "to_frame": 12, "text": "early"},"#,
        r#"{"from": 0.51, "to": "1.26", "text": "middle"}"#
    ))
    .unwrap();
    let frames: Vec<(u32, u32, &str)> = found[0]
        .cues
        .iter()
        .map(|c| (c.from, c.to, c.text.as_str()))
        .collect();
    assert_eq!(
        frames,
        [(0, 12, "early"), (12, 30, "middle"), (36, 48, "late")]
    );
    let long = format!(
        r#"{{"from_frame": 0, "to_frame": 1, "text": "{}"}}"#,
        "x".repeat(201)
    );
    for (bad, why) in [
        (r#"{"from_frame": 4, "to_frame": 4, "text": "x"}"#, "before"),
        (r#"{"from_frame": 0, "to_frame": 49, "text": "x"}"#, "48"),
        (r#"{"from": "1e1", "to": 2, "text": "x"}"#, "seconds"),
        (r#"{"from_frame": 0, "text": "x"}"#, "to"),
        (
            r#"{"from_frame": 0, "to_frame": 9, "text": "x"}, {"from_frame": 8, "to_frame": 9, "text": "y"}"#,
            "overlap",
        ),
        (long.as_str(), "200"),
    ] {
        let error = format!("{:#}", cues(bad).unwrap_err());
        assert!(error.contains(why), "{bad}: {error}");
    }
}
