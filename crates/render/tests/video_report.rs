//! Reporting `DrawItem::Video`: each distinct `(clip, frame)` of a frame takes the next of four texture slots in
//! draw order, and every item that draws nothing says why.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::video::{ClipMeta, VideoBus, VideoId, VideoSet};
use game::{DrawItem, DrawList, Rgba, Space};
use render::capture::{describe, describe_with};
use render::video::{FrameRgba, VideoDraw, VideoFrames, video_slots};
use std::sync::Arc;

static CLIPS: VideoSet = VideoSet::new(&[ClipMeta {
    id: VideoId(0),
    name: "intro",
    file: "intro.ogv",
    width: 2,
    height: 1,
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
}]);

/// Pixels for frames 0 to 47 of clip 0; frame 9 fails with a reason.
#[derive(Debug)]
struct Clip;

impl VideoFrames for Clip {
    fn frame(&self, video: VideoId, frame: u32) -> Option<FrameRgba> {
        (video == VideoId(0) && frame < 48 && frame != 9).then(|| FrameRgba {
            width: 2,
            height: 1,
            pixels: Arc::new(vec![frame as u8; 8]),
        })
    }

    fn error(&self, _video: VideoId, frame: u32) -> Option<String> {
        (frame == 9).then(|| "corrupt video: page".to_string())
    }
}

fn item(video: u16, frame: u32, layer: i8) -> DrawItem {
    DrawItem::Video {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(1)),
        video: VideoId(video),
        frame,
        source: None,
        angle: Angle::ZERO,
        flip_x: false,
        flip_y: false,
        tint: Rgba::new(255, 255, 255, 255),
        layer,
    }
}

fn list(items: Vec<DrawItem>) -> DrawList {
    let mut list = DrawList::default();
    for (i, item) in items.into_iter().enumerate() {
        list.push_in(Space::World, i as u32, false, item);
    }
    list
}

fn slots(draws: &[VideoDraw]) -> Vec<(u32, Option<u8>)> {
    draws.iter().map(|d| (d.frame, d.slot)).collect()
}

const FULL: &str = "more than MAX_VIDEO_TEXTURES distinct video frames";

#[test]
fn slots_follow_draw_order_and_a_fifth_key_is_omitted() {
    let items = vec![
        item(0, 5, 1),
        item(0, 6, 0),
        item(0, 5, 2),
        item(0, 7, 3),
        item(0, 8, 4),
        item(0, 10, 5),
    ];
    let got = video_slots(&list(items), Some(&Clip));
    assert_eq!(
        slots(&got.draws),
        [
            (6, Some(0)),
            (5, Some(1)),
            (5, Some(1)),
            (7, Some(2)),
            (8, Some(3)),
            (10, None),
        ]
    );
    assert_eq!(got.draws[5].omitted.as_deref(), Some(FULL));
    let keys: Vec<u32> = got.frames.iter().map(|(k, _)| k.frame).collect();
    assert_eq!(keys, [6, 5, 7, 8], "one upload per slot, in slot order");
    let later = video_slots(&list(vec![item(0, 10, 0)]), Some(&Clip));
    assert_eq!(
        slots(&later.draws),
        [(10, Some(0))],
        "a later frame starts afresh"
    );
}

#[test]
fn an_omitted_item_says_why() {
    let draw = list(vec![
        item(0, 9, 0),
        item(0, 48, 1),
        item(3, 1, 2),
        item(0, 1, 3),
    ]);
    let got = video_slots(&draw, Some(&Clip));
    assert_eq!(
        slots(&got.draws),
        [(9, None), (48, None), (1, None), (1, Some(0))]
    );
    assert_eq!(
        describe_with(&draw, &CLIPS, &got.draws),
        format!(
            "{}\nvideo intro frame 9: corrupt video: page\nvideo intro frame 48: no video pixels\n\
             video <unknown #3> frame 1: no video pixels",
            describe(&draw)
        )
    );
    let bare = video_slots(&draw, None);
    assert!(bare.frames.is_empty());
    assert_eq!(bare.draws[0].omitted.as_deref(), Some("no video provider"));
}

#[test]
fn a_composer_keeps_what_it_drew() {
    use render::capture::Capturer;
    use render::compose::GameFrame;
    let draw = list(vec![item(0, 5, 0), item(0, 9, 1)]);
    let plan = game::render::RenderPlan::default();
    let view = game::View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(9),
    };
    let frame = GameFrame::still(&draw, &plan, view, None, 255, 0, 60).with_videos(&Clip);
    let mut capturer = Capturer::new().expect("an adapter");
    capturer.capture_frame(&frame, [64, 36]).expect("a capture");
    assert_eq!(
        slots(capturer.composer().videos()),
        [(5, Some(0)), (9, None)]
    );
}
