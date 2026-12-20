//! Limits checked by `probe` and again at `open`, before any allocation sized from the file.

/// Largest accepted clip file, 256 MiB.
pub const MAX_CLIP_BYTES: u64 = 256 << 20;
/// Largest accepted picture width.
pub const MAX_WIDTH: u16 = 1920;
/// Largest accepted picture height.
pub const MAX_HEIGHT: u16 = 1080;
/// Largest accepted picture area, 1920 x 1080.
pub const MAX_PIXELS: u32 = 2_073_600;
/// Largest accepted display frame count.
pub const MAX_FRAMES: u32 = 216_000;
/// Largest accepted frame rate in frames per second (`fps_num <= MAX_FPS * fps_den`).
pub const MAX_FPS: u32 = 240;
/// Lowest accepted audio sample rate.
pub const MIN_AUDIO_RATE: u32 = 8_000;
/// Highest accepted audio sample rate.
pub const MAX_AUDIO_RATE: u32 = 192_000;
/// Most accepted audio channels (mono or stereo).
pub const MAX_AUDIO_CHANNELS: u8 = 2;
/// Most caption cues one clip may carry.
pub const MAX_CAPTION_CUES: usize = 512;
/// Most bytes one caption cue's text may use.
pub const MAX_CAPTION_BYTES: usize = 200;
/// Most clips open at once.
pub const MAX_OPEN_CLIPS: usize = 4;
/// RGBA frames cached per active clip: the current frame and the ones after it.
pub const FRAME_CACHE: usize = 3;
/// Clips the director and the worker keep decoded; further clips draw through the sync fallback.
pub const MAX_ACTIVE_CLIPS: usize = 2;
/// Streaming read buffer, 64 KiB.
pub const READ_BUFFER: usize = 64 << 10;
/// Largest Ogg page: 27-byte header, 255 lacing bytes and 255 * 255 body bytes.
pub const MAX_OGG_PAGE_BYTES: usize = 27 + 255 + 255 * 255;
