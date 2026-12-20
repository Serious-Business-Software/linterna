//! Drawing `DrawItem::Video`: a frame batches one `Pipe::Video(VideoKey)` per distinct key, nothing is drawn
//! without a provider, and a frame without pixels is omitted. No GPU is needed.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::video::VideoId;
use game::{DrawItem, DrawList, RenderPlan, Rgba, Space, View};
use render::compose::GameFrame;
use render::draw_list::camera_for_view;
use render::frame::{Frame, Pipe, build_frame_on_with};
use render::video::{FrameRgba, MAX_VIDEO_TEXTURES, VideoFrames, VideoKey};

/// A provider for one 48-frame clip, painting each frame a different flat colour; frames past the end and other
/// clips have no pixels.
#[derive(Debug)]
struct Clip {
    frames: u32,
}

impl VideoFrames for Clip {
    fn frame(&self, video: VideoId, frame: u32) -> Option<FrameRgba> {
        if video != VideoId(0) || frame >= self.frames {
            return None;
        }
        Some(FrameRgba {
            width: 2,
            height: 1,
            pixels: std::sync::Arc::new(vec![frame as u8, 0, 0, 255, frame as u8, 0, 0, 255]),
        })
    }
}

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn video(video: u16, frame: u32, x: i32, layer: i8) -> DrawItem {
    DrawItem::Video {
        center: pos(x, 0),
        half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(2)),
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

fn build(list: &DrawList, clips: Option<&dyn VideoFrames>) -> Frame {
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    };
    let camera = camera_for_view(&view, 16.0 / 9.0);
    let screen = render::frame::screen_camera();
    let mut frame = Frame::default();
    build_frame_on_with(list, list, 1.0, [&camera, &screen], clips, &mut frame);
    frame
}

fn list(items: Vec<DrawItem>) -> DrawList {
    let mut list = DrawList::default();
    for (i, item) in items.into_iter().enumerate() {
        list.push_in(Space::World, i as u32, false, item);
    }
    list
}

fn keys(frame: &Frame) -> Vec<(VideoKey, std::ops::Range<u32>)> {
    frame
        .batches
        .iter()
        .filter_map(|b| match b.pipe {
            Pipe::Video(key) => Some((key, b.range.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn one_video_item_builds_one_pipe_video_batch() {
    let clip = Clip { frames: 48 };
    let frame = build(&list(vec![video(0, 5, 0, 0)]), Some(&clip));
    assert_eq!(
        keys(&frame),
        [(
            VideoKey {
                video: VideoId(0),
                frame: 5
            },
            0..1
        )]
    );
    assert_eq!(frame.videos.len(), 1);
    let quad = frame.videos[0];
    assert_eq!(quad.half, [2.0, 2.0], "half an extent of 2 world units");
    assert_eq!(quad.tint, Rgba::new(255, 255, 255, 255).packed());
    assert_eq!(frame.batches.len(), 1);
    assert_eq!(MAX_VIDEO_TEXTURES, 4);
}

#[test]
fn two_frames_of_one_clip_batch_two_keys() {
    let clip = Clip { frames: 48 };
    let frame = build(
        &list(vec![video(0, 5, -4, 0), video(0, 6, 4, 0)]),
        Some(&clip),
    );
    assert_eq!(
        keys(&frame),
        [
            (
                VideoKey {
                    video: VideoId(0),
                    frame: 5
                },
                0..1
            ),
            (
                VideoKey {
                    video: VideoId(0),
                    frame: 6
                },
                1..2
            )
        ]
    );
    assert_eq!(frame.videos.len(), 2);
}

#[test]
fn an_unchanged_key_is_not_rebatched() {
    let clip = Clip { frames: 48 };
    let frame = build(
        &list(vec![
            video(0, 5, -4, 0),
            video(0, 5, 4, 0),
            video(0, 5, 0, 0),
        ]),
        Some(&clip),
    );
    assert_eq!(
        keys(&frame),
        [(
            VideoKey {
                video: VideoId(0),
                frame: 5
            },
            0..3
        )],
        "three items of one key share a batch"
    );
    let frame = build(
        &list(vec![
            video(0, 5, -4, 0),
            video(0, 6, 0, 0),
            video(0, 5, 4, 0),
        ]),
        Some(&clip),
    );
    assert_eq!(
        keys(&frame),
        [
            (
                VideoKey {
                    video: VideoId(0),
                    frame: 5
                },
                0..1
            ),
            (
                VideoKey {
                    video: VideoId(0),
                    frame: 6
                },
                1..2
            ),
            (
                VideoKey {
                    video: VideoId(0),
                    frame: 5
                },
                2..3
            )
        ],
        "a key returning after another key opens a new batch"
    );
}

#[test]
fn no_provider_draws_no_video_items() {
    let frame = build(&list(vec![video(0, 5, 0, 0)]), None);
    assert!(keys(&frame).is_empty());
    assert!(frame.videos.is_empty());
    assert!(frame.batches.is_empty());
}

#[test]
fn a_frame_without_pixels_is_omitted() {
    let clip = Clip { frames: 48 };
    let frame = build(
        &list(vec![
            video(0, 48, 0, 0),
            video(1, 0, 0, 0),
            video(0, 47, 0, 0),
        ]),
        Some(&clip),
    );
    assert_eq!(
        keys(&frame),
        [(
            VideoKey {
                video: VideoId(0),
                frame: 47
            },
            0..1
        )],
        "a frame at the end, another clip and one live item"
    );
    assert_eq!(frame.videos.len(), 1);
}

#[test]
fn a_clear_tint_draws_nothing() {
    let clip = Clip { frames: 48 };
    let mut hidden = video(0, 5, 0, 0);
    if let DrawItem::Video { tint, .. } = &mut hidden {
        *tint = Rgba::new(0, 0, 0, 0);
    }
    let frame = build(&list(vec![hidden]), Some(&clip));
    assert!(frame.batches.is_empty());
}

#[test]
fn a_frame_with_a_video_item_is_not_legacy() {
    let plan = RenderPlan::default();
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    };
    let empty = DrawList::default();
    let plain = GameFrame::still(&empty, &plan, view, None, 255, 0, 60);
    assert!(
        plain.is_legacy(),
        "an empty plain frame takes the legacy path"
    );
    let with_video = list(vec![video(0, 5, 0, 0)]);
    let frame = GameFrame::still(&with_video, &plan, view, None, 255, 0, 60);
    assert!(!frame.is_legacy(), "a video item leaves the legacy path");
    let clip = Clip { frames: 48 };
    let frame = frame.with_videos(&clip);
    assert!(frame.videos.is_some(), "with_videos attaches the provider");
    assert!(!frame.is_legacy());
    let debug = format!("{frame:?}");
    assert!(debug.contains("videos: Some"), "{debug}");
    let plain = plain.with_videos(&clip);
    assert!(plain.videos.is_some());
}
