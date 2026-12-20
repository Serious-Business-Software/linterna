//! `probe`: the headers, the last page granules, the length and the SHA-256 of a clip, without decoding.

use crate::bytes::{ClipBytes, sha256_bytes};
use crate::caps::MAX_FRAMES;
use crate::cursor::BytesCursor;
use crate::demux::PageState;
use crate::error::VideoError;
use crate::headers::scan;

/// What `probe` reads from a clip: the header facts, `frames` and `audio_frames` from the last page granules,
/// the byte length and the SHA-256.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipProbe {
    pub width: u16,
    pub height: u16,
    pub fps_num: u32,
    pub fps_den: u32,
    pub frames: u32,
    pub audio_rate: u32,
    pub audio_channels: u8,
    /// Stereo frames in the Vorbis sound track from the last granule; 0 for a silent clip.
    pub audio_frames: u64,
    pub bytes: u64,
    pub sha256: String,
}

/// `read_headers` plus `frames` and `audio_frames` from the last Theora and Vorbis page granules, the byte
/// length and a streaming SHA-256 over the whole file; it scans page headers only and never decodes a frame.
pub fn probe(bytes: &mut dyn ClipBytes) -> Result<ClipProbe, VideoError> {
    let bytes_len = bytes.len();
    let sha256 = sha256_bytes(bytes)?;
    let mut cursor = BytesCursor::new(bytes);
    let headers = scan(&mut cursor)?;
    let (mut video_granule, mut audio_granule) = (None, None);
    loop {
        if cursor.next_page()?.is_none() {
            break;
        }
        let state = PageState::parse(cursor.page())?;
        let Some(granule) = state.granule else {
            continue;
        };
        if state.serial == headers.video_serial {
            video_granule = Some(granule);
        } else if Some(state.serial) == headers.audio_serial {
            audio_granule = Some(granule);
        }
    }
    let Some(granule) = video_granule else {
        return Err(VideoError::Corrupt("the clip has no video pages".into()));
    };
    let frames = headers
        .theora
        .frame_count_from_granule_position(granule)
        .map_err(|e| VideoError::Corrupt(format!("Theora granule position: {e}")))?;
    if frames == 0 {
        return Err(VideoError::Corrupt("the clip has no video frames".into()));
    }
    if frames > u64::from(MAX_FRAMES) {
        return Err(VideoError::LimitExceeded(format!(
            "{frames} frames exceeds the {MAX_FRAMES} frame limit"
        )));
    }
    Ok(ClipProbe {
        width: headers.clip.width,
        height: headers.clip.height,
        fps_num: headers.clip.fps_num,
        fps_den: headers.clip.fps_den,
        frames: frames as u32,
        audio_rate: headers.clip.audio_rate,
        audio_channels: headers.clip.audio_channels,
        audio_frames: audio_granule.unwrap_or(0),
        bytes: bytes_len,
        sha256,
    })
}
