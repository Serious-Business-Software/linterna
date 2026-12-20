//! Video pixels for the renderer: one RGBA8 frame per texture slot, supplied by the host's `VideoFrames`
//! provider while a frame is built.

use game::video::VideoId;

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
    /// Why `(video, frame)` cannot be drawn, for `FrameReport.videos` and capture descriptions; `None` when it
    /// is available or the provider does not track errors.
    fn error(&self, _video: VideoId, _frame: u32) -> Option<String> {
        None
    }
}
