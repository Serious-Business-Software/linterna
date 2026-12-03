use xtask::assets::{Rgba, check_game, pack_game, png_bytes, read_manifest, write_game};

#[test]
fn the_asset_packer_emits_clip_constructors_in_frame_order() {
    let root = std::env::temp_dir().join(format!("linterna-asset-clips-{}", std::process::id()));
    std::fs::create_dir_all(root.join("src")).unwrap();
    let png = png_bytes(&Rgba::new(1, 1)).unwrap();
    std::fs::write(root.join("frame.png"), png).unwrap();
    std::fs::write(
        root.join("assets.json"),
        r#"{
            "images": {"right": "frame.png", "left": "frame.png"},
            "clips": {
                "walk": {"frames": ["right", "left", "right"], "ticks_per_frame": 3, "playback": "ping_pong"},
                "idle": {"frames": ["left"], "ticks_per_frame": 10, "playback": "loop"},
                "fall": {"frames": ["right"], "ticks_per_frame": 1, "playback": "once"}
            }
        }"#,
    )
    .unwrap();
    write_game(&root, &pack_game(&root).unwrap()).unwrap();
    assert!(check_game(&root).unwrap().is_empty());
    let output = std::fs::read_to_string(root.join("src/sprites.rs")).unwrap();
    std::fs::remove_dir_all(root).unwrap();
    for snippet in [
        "pub fn clip_walk() -> game::Clip",
        "game::Clip::new(vec![RIGHT, LEFT, RIGHT], 3, game::Playback::PingPong)",
        "game::Clip::new(vec![LEFT], 10, game::Playback::Loop)",
        "game::Clip::new(vec![RIGHT], 1, game::Playback::Once)",
    ] {
        assert!(output.contains(snippet), "missing {snippet} in {output}");
    }
}

#[test]
fn clips_report_invalid_names_frames_and_durations() {
    for (clips, expected) in [
        (
            r#"{"Bad": {"frames":["left"],"ticks_per_frame":1,"playback":"once"}}"#,
            "clip name",
        ),
        (
            r#"{"walk": {"frames":[],"ticks_per_frame":1,"playback":"once"}}"#,
            "at least one frame",
        ),
        (
            r#"{"walk": {"frames":["left"],"ticks_per_frame":0,"playback":"once"}}"#,
            "positive ticks_per_frame",
        ),
        (
            r#"{"walk": {"frames":["missing"],"ticks_per_frame":1,"playback":"once"}}"#,
            "unknown image",
        ),
    ] {
        let json = format!(r#"{{"images":{{"left":"left.png"}},"clips":{clips}}}"#);
        let err = read_manifest(&json).unwrap_err().to_string();
        assert!(err.contains(expected), "{err}");
    }
}
