//! The Ogg Theora and Vorbis header facts of a clip.

use oxideav_theora::{
    SetupHeaderTables, TheoraIdentHeader, decode_identification_header, decode_setup_header,
};

use crate::bytes::ClipBytes;
use crate::caps::{
    MAX_AUDIO_CHANNELS, MAX_AUDIO_RATE, MAX_FPS, MAX_HEIGHT, MAX_PIXELS, MAX_WIDTH, MIN_AUDIO_RATE,
};
use crate::cursor::BytesCursor;
use crate::demux::{PageState, Piece};
use crate::error::VideoError;

/// Header-only facts from the Ogg Theora and Vorbis headers: display size, frame rate and audio format. No
/// hash and no read past the header pages; `frames` is 0 because the header pages carry no frame count
/// (`probe` fills it from the last Theora page granule), and a silent clip has `audio_rate` 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipHeaders {
    pub width: u16,
    pub height: u16,
    pub fps_num: u32,
    pub fps_den: u32,
    pub frames: u32,
    pub audio_rate: u32,
    pub audio_channels: u8,
}

/// Reads only the Ogg pages carrying the Theora and Vorbis headers and returns their `ClipHeaders` with
/// `frames` 0; no hash, no scan past the header pages and no frame decode.
pub fn read_headers(bytes: &mut dyn ClipBytes) -> Result<ClipHeaders, VideoError> {
    let mut cursor = BytesCursor::new(bytes);
    Ok(scan(&mut cursor)?.clip)
}

/// The clip facts plus what `probe` and the decoder need: the Theora headers and the video serial.
#[allow(dead_code)] // the Theora parts are read by probe (VP-7) and the decoder (VP-8)
pub(crate) struct Headers {
    pub(crate) clip: ClipHeaders,
    pub(crate) theora: TheoraIdentHeader,
    pub(crate) setup: Box<SetupHeaderTables>,
    pub(crate) video_serial: u32,
    pub(crate) audio_serial: Option<u32>,
}

/// Refuses bytes that do not start with an Ogg capture pattern: a known container magic is
/// `UnsupportedContainer`, anything else `Corrupt`.
fn sniff<B: ClipBytes>(cursor: &mut BytesCursor<B>) -> Result<(), VideoError> {
    let mut head = [0u8; 8];
    let mut read = 0;
    while read < head.len() {
        let n = cursor.read_some(&mut head[read..])?;
        if n == 0 {
            break;
        }
        read += n;
    }
    if head[..read].starts_with(b"OggS") {
        cursor.seek(0)?;
        return Ok(());
    }
    let known: [(&[u8], &str); 3] = [
        (&[0x1a, 0x45, 0xdf, 0xa3], "Matroska"),
        (b"\x89PNG", "PNG"),
        (b"RIFF", "RIFF"),
    ];
    for (magic, name) in known {
        if head[..read].starts_with(magic) {
            return Err(VideoError::UnsupportedContainer(name.to_string()));
        }
    }
    if read >= 8 && &head[4..8] == b"ftyp" {
        return Err(VideoError::UnsupportedContainer("MP4".to_string()));
    }
    Err(VideoError::Corrupt(format!(
        "no Ogg capture pattern in the first {read} bytes"
    )))
}

/// The caps the Theora and Vorbis headers carry, each failure naming the limit it broke.
fn caps(width: u32, height: u32, fps_num: u32, fps_den: u32) -> Result<(), VideoError> {
    if width == 0 || height == 0 {
        return Err(VideoError::Corrupt(format!(
            "Theora picture is {width}x{height}"
        )));
    }
    if width > u32::from(MAX_WIDTH) || height > u32::from(MAX_HEIGHT) {
        return Err(VideoError::LimitExceeded(format!(
            "{width}x{height} exceeds the {MAX_WIDTH}x{MAX_HEIGHT} limit"
        )));
    }
    if width * height > MAX_PIXELS {
        return Err(VideoError::LimitExceeded(format!(
            "{width}x{height} exceeds the {MAX_PIXELS} pixel limit"
        )));
    }
    if fps_num == 0 || fps_den == 0 {
        return Err(VideoError::Corrupt(format!(
            "frame rate {fps_num}/{fps_den} is zero"
        )));
    }
    if fps_den > 1_000_000 {
        return Err(VideoError::LimitExceeded(format!(
            "frame rate denominator {fps_den} exceeds the 1000000 limit"
        )));
    }
    if fps_num < fps_den {
        return Err(VideoError::LimitExceeded(format!(
            "frame rate {fps_num}/{fps_den} is below the 1 fps limit"
        )));
    }
    if u64::from(fps_num) > u64::from(MAX_FPS) * u64::from(fps_den) {
        return Err(VideoError::LimitExceeded(format!(
            "frame rate {fps_num}/{fps_den} exceeds the {MAX_FPS} fps limit"
        )));
    }
    Ok(())
}

/// A header packet's type byte and six-byte stream magic.
fn check_packet(packet: &[u8], kind: u8, magic: &[u8], name: &str) -> Result<(), VideoError> {
    if packet.first() == Some(&kind) && packet.get(1..7) == Some(magic) {
        return Ok(());
    }
    Err(VideoError::Corrupt(format!(
        "expected the {name} header packet"
    )))
}

/// Scans `cursor` from the first page through the header pages of both logical streams; on return the cursor
/// is positioned at the first page after the last header page.
pub(crate) fn scan<B: ClipBytes>(cursor: &mut BytesCursor<B>) -> Result<Headers, VideoError> {
    sniff(cursor)?;
    let mut theora = None;
    let mut setup = None;
    let mut video_serial = None;
    let mut video_headers = 0u8;
    let mut audio = None;
    let mut audio_serial = None;
    let mut audio_headers = 0u8;
    let mut data = false;
    let mut join = Vec::new();
    loop {
        if cursor.next_page()?.is_none() {
            break;
        }
        let mut state = PageState::parse(cursor.page())?;
        let page = cursor.page();
        let serial = state.serial;
        if state.is_first() {
            if data {
                return Err(VideoError::Corrupt(
                    "beginning-of-stream page after data pages".into(),
                ));
            }
            let Some(Piece::Whole(ident)) = state.next_piece(page) else {
                return Err(VideoError::Corrupt(
                    "beginning-of-stream page without a whole identification header".into(),
                ));
            };
            if ident.first() == Some(&0x80) && ident.get(1..7) == Some(b"theora".as_slice()) {
                let ident = decode_identification_header(ident).map_err(|e| {
                    VideoError::Corrupt(format!("Theora identification header: {e}"))
                })?;
                caps(ident.picw, ident.pich, ident.frn, ident.frd)?;
                theora = Some(ident);
                video_serial = Some(serial);
                video_headers = 1;
            } else if ident.first() == Some(&0x01) && ident.get(1..7) == Some(b"vorbis".as_slice())
            {
                if ident.len() < 30 {
                    return Err(VideoError::Corrupt(
                        "Vorbis identification header is short".into(),
                    ));
                }
                let mut version = [0u8; 4];
                version.copy_from_slice(&ident[7..11]);
                if u32::from_le_bytes(version) != 0 {
                    return Err(VideoError::UnsupportedCodec(format!(
                        "Vorbis version {}",
                        u32::from_le_bytes(version)
                    )));
                }
                let channels = ident[11];
                if channels == 0 || channels > MAX_AUDIO_CHANNELS {
                    return Err(VideoError::UnsupportedCodec(format!(
                        "{channels} Vorbis channels, at most {MAX_AUDIO_CHANNELS}"
                    )));
                }
                let mut rate = [0u8; 4];
                rate.copy_from_slice(&ident[12..16]);
                let rate = u32::from_le_bytes(rate);
                if !(MIN_AUDIO_RATE..=MAX_AUDIO_RATE).contains(&rate) {
                    return Err(VideoError::UnsupportedCodec(format!(
                        "Vorbis rate {rate} Hz is outside {MIN_AUDIO_RATE} to {MAX_AUDIO_RATE}"
                    )));
                }
                if ident[29] & 1 == 0 {
                    return Err(VideoError::Corrupt(
                        "Vorbis identification header framing bit is clear".into(),
                    ));
                }
                audio = Some((rate, channels));
                audio_serial = Some(serial);
                audio_headers = 1;
            } else {
                return Err(VideoError::UnsupportedCodec(format!(
                    "Ogg stream 0x{serial:08x} is neither Theora nor Vorbis"
                )));
            }
            continue;
        }
        data = true;
        let video = video_serial == Some(serial) && video_headers < 3;
        let audio_headers_here = audio_serial == Some(serial) && audio_headers < 3;
        if video || audio_headers_here {
            while let Some(piece) = state.next_piece(page) {
                let packet = match piece {
                    Piece::Whole(bytes) => bytes,
                    Piece::Start(bytes) => {
                        join.clear();
                        join.extend_from_slice(bytes);
                        continue;
                    }
                    Piece::Middle(bytes) => {
                        join.extend_from_slice(bytes);
                        continue;
                    }
                    Piece::End(bytes) => {
                        join.extend_from_slice(bytes);
                        &join[..]
                    }
                };
                if video {
                    if video_headers == 1 {
                        check_packet(packet, 0x81, b"theora", "Theora comment")?;
                        video_headers = 2;
                    } else {
                        check_packet(packet, 0x82, b"theora", "Theora setup")?;
                        let tables = decode_setup_header(packet).map_err(|e| {
                            VideoError::Corrupt(format!("Theora setup header: {e}"))
                        })?;
                        setup = Some(Box::new(tables));
                        video_headers = 3;
                    }
                    if video_headers == 3 {
                        break;
                    }
                } else {
                    if audio_headers == 1 {
                        check_packet(packet, 0x03, b"vorbis", "Vorbis comment")?;
                        audio_headers = 2;
                    } else {
                        check_packet(packet, 0x05, b"vorbis", "Vorbis setup")?;
                        audio_headers = 3;
                    }
                    if audio_headers == 3 {
                        break;
                    }
                }
            }
        }
        let audio_done = audio_serial.is_none() || audio_headers == 3;
        if video_serial.is_none() && audio_done {
            return Err(VideoError::UnsupportedCodec(
                "the Ogg stream carries no Theora video".into(),
            ));
        }
        if video_headers == 3 && audio_done {
            break;
        }
    }
    match (theora, setup, video_serial) {
        (Some(theora), Some(setup), Some(video_serial)) if video_headers == 3 => {
            if audio_serial.is_some() && audio_headers < 3 {
                return Err(VideoError::Corrupt(
                    "the Vorbis headers are truncated".into(),
                ));
            }
            let (audio_rate, audio_channels) = audio.unwrap_or((0, 0));
            Ok(Headers {
                clip: ClipHeaders {
                    width: theora.picw as u16,
                    height: theora.pich as u16,
                    fps_num: theora.frn,
                    fps_den: theora.frd,
                    frames: 0,
                    audio_rate,
                    audio_channels,
                },
                theora,
                setup,
                video_serial,
                audio_serial,
            })
        }
        _ => Err(VideoError::Corrupt(
            "the Theora headers are truncated".into(),
        )),
    }
}
