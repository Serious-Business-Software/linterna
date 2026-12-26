//! Video pixels for the renderer: one RGBA8 frame per texture slot, supplied by the host's `VideoFrames`
//! provider while a frame is built.

use crate::frame::layer;
use game::video::VideoId;
use game::{DrawItem, DrawList};

/// One decoded RGBA8 frame ready for upload; `pixels.len() == width * height * 4`, top-down, alpha 255.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameRgba {
    /// Frame width in pixels.
    pub width: u16,
    /// Frame height in pixels.
    pub height: u16,
    /// RGBA8 pixels, `width * height * 4` bytes, shared so a draw never copies a frame.
    pub pixels: std::sync::Arc<Vec<u8>>,
}

/// The key of one video texture slot: a clip and one of its frames. Two items with the same clip and different
/// frames get different keys and different slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VideoKey {
    /// The clip.
    pub video: VideoId,
    /// The display frame of that clip.
    pub frame: u32,
}

/// The most distinct `(video, frame)` pairs one frame can draw; more pairs in a frame draw nothing for the extra
/// items and are reported as omitted.
pub const MAX_VIDEO_TEXTURES: usize = 4;

/// Pixels for video items, supplied by the host. Called synchronously while a frame is built; it must not block
/// on a worker and returns `None` when the clip or frame is unavailable, in which case the item draws nothing.
/// `Debug` is required so `GameFrame` keeps its derived `Debug`.
pub trait VideoFrames: std::fmt::Debug {
    /// The pixels of `frame` of `video`, or `None` when they cannot be drawn (which omits the item).
    fn frame(&self, video: VideoId, frame: u32) -> Option<FrameRgba>;
    /// Whether an enlarged frame keeps its pixels as sharp squares instead of blending between them, for pixel
    /// art. It holds for everything this provider supplies.
    fn sharp(&self) -> bool {
        false
    }
    /// Why `(video, frame)` cannot be drawn, for `FrameReport.videos` and capture descriptions; `None` when it
    /// is available or the provider does not track errors.
    fn error(&self, _video: VideoId, _frame: u32) -> Option<String> {
        None
    }
}

/// One `DrawItem::Video` in a frame and what the renderer does with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoDraw {
    /// The clip.
    pub video: VideoId,
    /// The display frame of that clip.
    pub frame: u32,
    /// The texture slot (0 to `MAX_VIDEO_TEXTURES - 1`) it samples, or `None` when omitted.
    pub slot: Option<u8>,
    /// Why it draws nothing: no provider, the provider's error, or over `MAX_VIDEO_TEXTURES` distinct keys.
    pub omitted: Option<String>,
}

/// The video textures of one frame: the pixels of each slot and what every video item does.
#[derive(Debug, Default)]
pub struct VideoSlots {
    /// Slot `n` is entry `n`: the `n`th distinct key in draw order.
    pub frames: Vec<(VideoKey, FrameRgba)>,
    /// Every video item of the list, in draw order.
    pub draws: Vec<VideoDraw>,
}

/// Assigns the frame's texture slots to the video items of `curr` in draw order (space, layer, list order),
/// asking `videos` once for the pixels of each distinct key that has a slot free.
pub fn video_slots(curr: &DrawList, videos: Option<&dyn VideoFrames>) -> VideoSlots {
    let mut items: Vec<_> = curr
        .items()
        .iter()
        .enumerate()
        .filter_map(|(i, e)| match e.2 {
            DrawItem::Video { video, frame, .. } => {
                Some((curr.space(i), layer(&e.2), i, VideoKey { video, frame }))
            }
            _ => None,
        })
        .collect();
    items.sort_unstable_by_key(|i| (i.0, i.1, i.2));
    let mut out = VideoSlots::default();
    for (.., key) in items {
        let (slot, omitted) = match slot_of(&mut out.frames, videos, key) {
            Ok(slot) => (Some(slot), None),
            Err(why) => (None, Some(why)),
        };
        let (video, frame) = (key.video, key.frame);
        out.draws.push(VideoDraw {
            video,
            frame,
            slot,
            omitted,
        });
    }
    out
}

/// The slot of `key`, taking the next free one for a key not yet in `frames`.
fn slot_of(
    frames: &mut Vec<(VideoKey, FrameRgba)>,
    videos: Option<&dyn VideoFrames>,
    key: VideoKey,
) -> Result<u8, String> {
    let videos = videos.ok_or("no video provider")?;
    if let Some(at) = frames.iter().position(|f| f.0 == key) {
        return Ok(at as u8);
    }
    if frames.len() == MAX_VIDEO_TEXTURES {
        return Err("more than MAX_VIDEO_TEXTURES distinct video frames".to_string());
    }
    let Some(pixels) = videos.frame(key.video, key.frame) else {
        let why = videos.error(key.video, key.frame);
        return Err(why.unwrap_or_else(|| "no video pixels".to_string()));
    };
    let size = usize::from(pixels.width) * usize::from(pixels.height) * 4;
    if size == 0 || pixels.pixels.len() != size {
        return Err("bad video frame size".to_string());
    }
    frames.push((key, pixels));
    Ok(frames.len() as u8 - 1)
}
