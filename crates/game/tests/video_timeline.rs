//! The integer video timeline: frame selection, end tick, looping, audio samples, captions and duration.

use game::video::{CaptionCue, ClipMeta, MAX_VIDEO_FRAMES, Playhead, VideoBus, VideoId, VideoSet};

const CUES: &[CaptionCue] = &[
    CaptionCue {
        from: 0,
        to: 24,
        text: "first second",
    },
    CaptionCue {
        from: 24,
        to: 48,
        text: "second second",
    },
];

const OVERLAPPING: &[CaptionCue] = &[
    CaptionCue {
        from: 0,
        to: 48,
        text: "throughout",
    },
    CaptionCue {
        from: 10,
        to: 20,
        text: "overlap",
    },
];

static CLIPS: [ClipMeta; 2] = [
    ClipMeta {
        id: VideoId(0),
        name: "intro",
        file: "intro.ogv",
        width: 320,
        height: 180,
        fps_num: 24,
        fps_den: 1,
        frames: 48,
        audio_rate: 48_000,
        audio_channels: 2,
        audio_frames: 96_000,
        bus: VideoBus::Music,
        volume: 255,
        captions: CUES,
        license: "CC0-1.0",
        attribution: "Linterna test clip",
        sha256: "7e4ccc98840e19bf290c37d70a0969c2fc086b52c30e2ac4ae0b5113d4a6d277",
        bytes: 25_476,
    },
    ClipMeta {
        id: VideoId(1),
        name: "outro",
        file: "outro.ogv",
        width: 320,
        height: 180,
        fps_num: 30_000,
        fps_den: 1_001,
        frames: 30,
        audio_rate: 0,
        audio_channels: 0,
        audio_frames: 0,
        bus: VideoBus::Sfx,
        volume: 128,
        captions: OVERLAPPING,
        license: "CC0-1.0",
        attribution: "Linterna test clip",
        sha256: "",
        bytes: 0,
    },
];

static MISMATCHED: [ClipMeta; 1] = [ClipMeta {
    id: VideoId(5),
    name: "misplaced",
    file: "intro.ogv",
    width: 320,
    height: 180,
    fps_num: 24,
    fps_den: 1,
    frames: 48,
    audio_rate: 0,
    audio_channels: 0,
    audio_frames: 0,
    bus: VideoBus::Music,
    volume: 255,
    captions: &[],
    license: "CC0-1.0",
    attribution: "",
    sha256: "",
    bytes: 0,
}];

const TICK_RATES: [u32; 3] = [30, 60, 120];

#[test]
fn the_formulas_hold_at_30_60_and_120_ticks_per_second() {
    let clip = &CLIPS[0];
    for r in TICK_RATES {
        for elapsed in 0..=240u32 {
            let frames = (u128::from(elapsed) * 24 / u128::from(r)) as u32;
            assert_eq!(
                clip.frame_at(elapsed, r),
                frames,
                "frame_at({elapsed}, {r})"
            );
            let samples = u64::from(elapsed) * 48_000 / u64::from(r);
            assert_eq!(
                clip.audio_frame_at(elapsed, r),
                samples,
                "audio_frame_at({elapsed}, {r})"
            );
        }
        for frame in 0..=48u32 {
            let ticks = (u128::from(frame) * u128::from(r)).div_ceil(24) as u32;
            assert_eq!(
                clip.ticks_at_frame(frame, r),
                ticks,
                "ticks_at_frame({frame}, {r})"
            );
            let samples = clip.audio_frame_at(clip.ticks_at_frame(frame.min(47), r), r);
            assert_eq!(
                clip.sample_at_frame(frame, r),
                samples,
                "sample_at_frame({frame}, {r})"
            );
        }
        assert_eq!(clip.ticks(r), clip.ticks_at_frame(48, r));
        assert_eq!(clip.ticks(r), 2 * r, "two seconds at {r} ticks per second");
    }
}

#[test]
fn a_zero_tick_rate_is_treated_as_one_everywhere() {
    let clip = &CLIPS[0];
    for tick in 0..=100u32 {
        assert_eq!(clip.frame_at(tick, 0), clip.frame_at(tick, 1));
        assert_eq!(clip.audio_frame_at(tick, 0), clip.audio_frame_at(tick, 1));
        assert_eq!(
            clip.playhead(0, 0, 0, tick, 0, false),
            clip.playhead(0, 0, 0, tick, 1, false)
        );
        assert_eq!(
            clip.playhead(0, 0, 0, tick, 0, true),
            clip.playhead(0, 0, 0, tick, 1, true)
        );
    }
    for frame in 0..=48u32 {
        assert_eq!(clip.ticks_at_frame(frame, 0), clip.ticks_at_frame(frame, 1));
        assert_eq!(
            clip.sample_at_frame(frame, 0),
            clip.sample_at_frame(frame, 1)
        );
    }
    assert_eq!(clip.ticks(0), clip.ticks(1));
}

#[test]
fn a_non_looping_clip_ends_at_offset_120_at_60hz() {
    let clip = &CLIPS[0];
    assert_eq!(clip.ticks(60), 120);
    assert_eq!(
        clip.ticks_at_frame(47, 60),
        118,
        "frame 47 starts at offset 118"
    );
    for tick in [118u32, 119] {
        let head = clip.playhead(0, 0, 0, tick, 60, false);
        assert_eq!(
            head,
            Playhead {
                frame: 47,
                loops: 0,
                ended: false
            },
            "tick {tick}"
        );
    }
    let end = clip.playhead(0, 0, 0, 120, 60, false);
    assert_eq!(
        end,
        Playhead {
            frame: 47,
            loops: 0,
            ended: true
        }
    );
    for tick in [121u32, 200, 10_000] {
        let head = clip.playhead(0, 0, 0, tick, 60, false);
        assert!(
            head.ended,
            "tick {tick} holds the last frame and stays ended"
        );
        assert_eq!(head.frame, 47);
        assert_eq!(head.loops, 0);
    }
    assert_eq!(clip.playhead(0, 0, 0, 0, 60, false).frame, 0);
    assert_eq!(clip.playhead(0, 0, 0, 2, 60, false).frame, 0);
    assert_eq!(clip.playhead(0, 0, 0, 3, 60, false).frame, 1);
}

#[test]
fn a_looping_clip_wraps_at_the_same_point_and_never_ends() {
    let clip = &CLIPS[0];
    assert_eq!(
        clip.playhead(0, 0, 0, 118, 60, true),
        Playhead {
            frame: 47,
            loops: 0,
            ended: false
        }
    );
    assert_eq!(
        clip.playhead(0, 0, 0, 119, 60, true),
        Playhead {
            frame: 47,
            loops: 0,
            ended: false
        }
    );
    assert_eq!(
        clip.playhead(0, 0, 0, 120, 60, true),
        Playhead {
            frame: 0,
            loops: 1,
            ended: false
        }
    );
    assert_eq!(
        clip.playhead(0, 0, 0, 240, 60, true),
        Playhead {
            frame: 0,
            loops: 2,
            ended: false
        }
    );
    for tick in [120u32, 121, 240, 1_000, 100_000] {
        let head = clip.playhead(0, 0, 0, tick, 60, true);
        assert!(!head.ended, "a looping clip never ends (tick {tick})");
        assert!(head.frame < 48);
        assert_eq!(head.loops, tick / 120, "one loop per 120 ticks");
    }
    assert_eq!(clip.playhead(5, 0, 3, 5 + 120, 60, true).loops, 4);
}

#[test]
fn a_seek_to_frame_30_ends_at_the_right_later_tick() {
    let clip = &CLIPS[0];
    // 18 frames remain from frame 30; at 60 Hz they take 45 ticks, so the segment ends at tick 10 + 45.
    let head = clip.playhead(10, 30, 0, 54, 60, false);
    assert_eq!(
        head,
        Playhead {
            frame: 47,
            loops: 0,
            ended: false
        }
    );
    let end = clip.playhead(10, 30, 0, 55, 60, false);
    assert_eq!(
        end,
        Playhead {
            frame: 47,
            loops: 0,
            ended: true
        }
    );
    assert!(clip.playhead(10, 30, 0, 10, 60, false).frame == 30);
}

#[test]
fn audio_samples_follow_the_tick_clock() {
    let clip = &CLIPS[0];
    assert_eq!(clip.audio_frames, 96_000);
    assert_eq!(clip.audio_frame_at(60, 60), 48_000);
    assert_eq!(clip.audio_frame_at(120, 60), 96_000);
    assert_eq!(clip.sample_at_frame(47, 60), 94_400);
    assert_eq!(clip.sample_at_frame(0, 60), 0);
    assert_eq!(clip.sample_at_frame(30, 60), 60_000);
    assert_eq!(clip.sample_at_frame(999, 60), clip.sample_at_frame(47, 60));
    let silent = &CLIPS[1];
    assert_eq!(silent.audio_rate, 0);
    assert_eq!(silent.audio_frame_at(60, 60), 0);
    assert_eq!(silent.sample_at_frame(10, 60), 0);
    assert_eq!(silent.audio_frames, 0);
}

#[test]
fn a_start_frame_past_the_end_clamps_to_the_last_frame() {
    let clip = &CLIPS[0];
    for looping in [false, true] {
        assert_eq!(
            clip.playhead(0, 999, 0, 0, 60, looping).frame,
            47,
            "looping {looping}"
        );
        assert_eq!(clip.playhead(0, 47, 0, 0, 60, looping).frame, 47);
    }
    assert!(!clip.playhead(0, 999, 0, 0, 60, false).ended);
    assert!(clip.playhead(0, 999, 0, 3, 60, false).ended);
    assert_eq!(
        clip.playhead(0, 999, 0, 3, 60, true),
        Playhead {
            frame: 0,
            loops: 1,
            ended: false
        }
    );
}

#[test]
fn extreme_values_do_not_overflow() {
    let extreme = ClipMeta {
        id: VideoId(0),
        name: "extreme",
        file: "x.ogv",
        width: 1920,
        height: 1080,
        fps_num: 240_000_000,
        fps_den: 1_000_000,
        frames: MAX_VIDEO_FRAMES,
        audio_rate: 192_000,
        audio_channels: 2,
        audio_frames: 1 << 40,
        bus: VideoBus::Music,
        volume: 255,
        captions: &[],
        license: "CC0-1.0",
        attribution: "",
        sha256: "",
        bytes: 0,
    };
    assert_eq!(MAX_VIDEO_FRAMES, 216_000);
    assert_eq!(extreme.frame_at(u32::MAX, 1), u32::MAX, "saturates");
    assert_eq!(extreme.ticks_at_frame(u32::MAX, 1), 17_895_698);
    assert_eq!(extreme.ticks_at_frame(MAX_VIDEO_FRAMES, 1), 900);
    assert_eq!(extreme.ticks(60), 54_000);
    let head = extreme.playhead(0, 0, u32::MAX - 1, u32::MAX, 1, true);
    assert_eq!(head.loops, u32::MAX, "the loop count saturates");
    let end = extreme.playhead(0, 0, 0, u32::MAX, 1, false);
    assert!(end.ended);
    assert_eq!(end.frame, MAX_VIDEO_FRAMES - 1);
    assert_eq!(extreme.frame_at(u32::MAX, 0), extreme.frame_at(u32::MAX, 1));
    assert_eq!(
        extreme.audio_frame_at(u32::MAX, 1),
        u64::from(u32::MAX) * 192_000
    );
    assert!(extreme.duration_ms() > 0);
    let slow = ClipMeta {
        fps_num: 1,
        fps_den: 1_000_000,
        frames: MAX_VIDEO_FRAMES,
        ..extreme
    };
    assert_eq!(
        slow.ticks(120),
        (u128::from(MAX_VIDEO_FRAMES) * 120 * 1_000_000)
            .div_ceil(1)
            .min(u128::from(u32::MAX)) as u32
    );
    assert_eq!(slow.ticks(120), u32::MAX, "saturates rather than wrapping");
    assert_eq!(
        slow.duration_ms(),
        u32::MAX,
        "saturates rather than wrapping"
    );
    let _ = slow.playhead(u32::MAX, u32::MAX, u32::MAX, 0, 0, false);
}

#[test]
fn caption_cues_are_inclusive_at_from_and_exclusive_at_to() {
    let clip = &CLIPS[0];
    assert_eq!(clip.captions_at(0)[0].text, "first second");
    assert_eq!(clip.captions_at(23)[0].text, "first second");
    assert_eq!(clip.captions_at(24)[0].text, "second second");
    assert_eq!(clip.captions_at(47)[0].text, "second second");
    assert!(
        clip.captions_at(48).is_empty(),
        "a frame at the end has no cue"
    );
    assert!(clip.captions_at(1_000).is_empty());
    let overlapping = &CLIPS[1];
    assert_eq!(overlapping.captions_at(0).len(), 1);
    assert_eq!(
        overlapping.captions_at(10).len(),
        2,
        "both overlapping cues"
    );
    assert_eq!(overlapping.captions_at(10)[0].text, "throughout");
    assert_eq!(overlapping.captions_at(10)[1].text, "overlap");
    assert_eq!(overlapping.captions_at(20).len(), 1, "overlap ends at 20");
    assert_eq!(overlapping.captions_at(29).len(), 1);
    assert!(
        overlapping.captions_at(30).is_empty(),
        "the last frame is 29"
    );
}

#[test]
fn duration_ms_is_whole_milliseconds() {
    assert_eq!(CLIPS[0].duration_ms(), 2_000);
    assert_eq!(CLIPS[1].duration_ms(), 1_001, "30 frames at 30000/1001");
}

#[test]
fn the_video_set_checks_ids_and_name_order() {
    let set = VideoSet::new(&CLIPS);
    assert_eq!(set.len(), 2);
    assert!(!set.is_empty());
    assert_eq!(set.get(VideoId(0)).map(|c| c.name), Some("intro"));
    assert_eq!(set.get(VideoId(1)).map(|c| c.name), Some("outro"));
    assert!(set.get(VideoId(2)).is_none());
    assert_eq!(set.by_name("intro").map(|c| c.id), Some(VideoId(0)));
    assert_eq!(set.by_name("outro").map(|c| c.bus), Some(VideoBus::Sfx));
    assert!(set.by_name("missing").is_none());
    let names: Vec<&str> = set.iter().map(|c| c.name).collect();
    assert_eq!(names, ["intro", "outro"], "name order");
    let empty = VideoSet::EMPTY;
    assert!(empty.is_empty());
    assert_eq!(empty.len(), 0);
    assert!(empty.get(VideoId(0)).is_none());
    assert_eq!(empty.iter().count(), 0);
    let bad = VideoSet::new(&MISMATCHED);
    assert!(
        bad.get(VideoId(0)).is_none(),
        "a mismatched id never aliases a clip"
    );
    assert!(bad.get(VideoId(5)).is_none());
}

#[test]
fn the_timeline_module_uses_no_float() {
    let source =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/video.rs")).unwrap();
    for word in ["f32", "f64"] {
        assert!(!source.contains(word), "{word} in game/src/video.rs");
    }
}
