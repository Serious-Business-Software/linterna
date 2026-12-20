//! `VideoDecoder` decodes the committed clip frame by frame to planes that match ffmpeg 8.0.1's raw YUV.

use std::io::Cursor;
use std::sync::atomic::{AtomicU32, Ordering};

use ogg::reading::PacketReader;
use ogg::{PacketWriteEndInfo, PacketWriter};
use video::{ChromaFormat, ClipBytes, FileBytes, PlaneFrame, VideoDecoder, VideoError, sha256};

const CLIP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/intro.ogv");
const README: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/README.md");
const FRAMES: u32 = 48;

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_path(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!("video-decode-{}-{n}-{tag}", std::process::id()))
}

fn clip_bytes() -> Vec<u8> {
    std::fs::read(CLIP).unwrap_or_else(|e| panic!("reading {CLIP}: {e}"))
}

/// The 48 Y-plane SHA-256 values the README records from ffmpeg 8.0.1's raw YUV output.
fn ffmpeg_y_hashes() -> Vec<String> {
    let readme = std::fs::read_to_string(README).unwrap();
    let mut hashes = vec![String::new(); FRAMES as usize];
    for line in readme.lines() {
        let Some(cells) = line.strip_prefix("| ") else {
            continue;
        };
        let cells: Vec<&str> = cells.split('|').map(str::trim).collect();
        let Some(frame) = cells.first().and_then(|n| n.parse::<u32>().ok()) else {
            continue;
        };
        if frame < FRAMES {
            hashes[frame as usize] = cells.get(1).unwrap_or(&"").to_string();
        }
    }
    assert!(hashes.iter().all(|h| h.len() == 64), "48 Y-plane hashes");
    hashes
}

#[test]
fn decoding_all_frames_matches_the_ffmpeg_y_planes() {
    let mut decoder = VideoDecoder::open(Box::new(ClipBytesFrom(clip_bytes()))).unwrap();
    let expected = ffmpeg_y_hashes();
    let mut out = PlaneFrame::default();
    for frame in 0..FRAMES {
        decoder.frame_planes(frame, &mut out).unwrap();
        assert_eq!(decoder.current_frame(), Some(frame));
        assert_eq!((out.width, out.height), (320, 180));
        assert_eq!(out.chroma, ChromaFormat::C420);
        assert_eq!(out.y.len(), 320 * 180);
        assert_eq!((out.u.len(), out.v.len()), (160 * 90, 160 * 90));
        assert_eq!(sha256(&out.y), expected[frame as usize], "frame {frame}");
    }
    assert_eq!(
        decoder.headers().frames,
        0,
        "frame 47 is held before the end"
    );
    let mut past = PlaneFrame::default();
    decoder.frame_planes(FRAMES, &mut past).unwrap();
    assert_eq!(
        past, out,
        "a frame at the end clamps to the last display frame"
    );
    assert_eq!(decoder.current_frame(), Some(FRAMES - 1));
    assert_eq!(
        decoder.headers().frames,
        FRAMES,
        "the end of the clip was seen"
    );
}

#[test]
fn consecutive_frames_differ() {
    let mut decoder = VideoDecoder::open(Box::new(ClipBytesFrom(clip_bytes()))).unwrap();
    let mut a = PlaneFrame::default();
    let mut b = PlaneFrame::default();
    decoder.frame_planes(16, &mut a).unwrap();
    decoder.frame_planes(17, &mut b).unwrap();
    assert_ne!(a.y, b.y, "the counter moves between frames");
    assert_ne!(sha256(&a.y), sha256(&b.y));
}

#[test]
fn a_leading_duplicate_packet_decodes_the_same_frames() {
    let clip = clip_bytes();
    let first = PacketReader::new(Cursor::new(clip.clone()))
        .read_packet()
        .unwrap()
        .unwrap();
    let video_serial = first.stream_serial();
    let mut reader = PacketReader::new(Cursor::new(clip.clone()));
    let mut writer = PacketWriter::new(Vec::new());
    let mut inserted = false;
    while let Some(packet) = reader.read_packet().unwrap() {
        let serial = packet.stream_serial();
        let header = packet.data.first().is_some_and(|b| b & 0x80 != 0);
        let last = packet.last_in_stream();
        let end_page = packet.last_in_page() || last;
        let absgp = packet.absgp_page();
        let data = packet.data;
        if !inserted && serial == video_serial && !header {
            writer
                .write_packet(Vec::new(), serial, PacketWriteEndInfo::NormalPacket, 0)
                .unwrap();
            inserted = true;
        }
        let info = match (last, end_page) {
            (true, _) => PacketWriteEndInfo::EndStream,
            (false, true) => PacketWriteEndInfo::EndPage,
            (false, false) => PacketWriteEndInfo::NormalPacket,
        };
        writer.write_packet(data, serial, info, absgp).unwrap();
    }
    assert!(inserted, "a video data packet was found");
    let path = temp_path("duplicate.ogv");
    std::fs::write(&path, writer.into_inner()).unwrap();
    let mut decoder = VideoDecoder::open(Box::new(FileBytes::open(&path).unwrap())).unwrap();
    let expected = ffmpeg_y_hashes();
    let mut out = PlaneFrame::default();
    for frame in 0..FRAMES {
        decoder.frame_planes(frame, &mut out).unwrap();
        assert_eq!(decoder.current_frame(), Some(frame));
        assert_eq!(sha256(&out.y), expected[frame as usize], "frame {frame}");
    }
    let _ = std::fs::remove_file(&path);
}

#[test]
fn open_reads_only_the_header_pages() {
    let clip = clip_bytes();
    let mut before = Before {
        data: clip,
        limit: 6728,
    };
    let mut decoder = VideoDecoder::open(Box::new(before.clone())).unwrap();
    assert_eq!(decoder.headers().width, 320);
    assert_eq!(decoder.headers().frames, 0, "no data page was read at open");
    assert_eq!(decoder.current_frame(), None);
    let mut out = PlaneFrame::default();
    let error = decoder.frame_planes(0, &mut out).unwrap_err();
    assert!(matches!(error, VideoError::Io(_)), "{error:?}");
    before.limit = u64::MAX;
    let mut decoder = VideoDecoder::open(Box::new(before)).unwrap();
    decoder.frame_planes(0, &mut out).unwrap();
    assert_eq!(decoder.headers().frames, 0, "still no end of clip seen");
}

#[test]
fn the_decoder_is_send() {
    fn assert_send<T: Send>() {}
    assert_send::<VideoDecoder>();
    assert_send::<Box<dyn ClipBytes>>();
}

/// Clip bytes served from memory.
#[derive(Debug, Clone)]
struct ClipBytesFrom(Vec<u8>);

impl ClipBytes for ClipBytesFrom {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }

    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError> {
        let start = offset as usize;
        if start >= self.0.len() {
            return Ok(0);
        }
        let n = out.len().min(self.0.len() - start);
        out[..n].copy_from_slice(&self.0[start..start + n]);
        Ok(n)
    }
}

/// Clip bytes whose reads fail at or past `limit`, like a window that has not fetched the data pages.
#[derive(Debug, Clone)]
struct Before {
    data: Vec<u8>,
    limit: u64,
}

impl ClipBytes for Before {
    fn len(&self) -> u64 {
        self.data.len() as u64
    }

    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError> {
        if offset >= self.limit {
            return Err(VideoError::Io(format!(
                "read at {offset} is past the headers"
            )));
        }
        let start = offset as usize;
        if start >= self.data.len() {
            return Ok(0);
        }
        let n = out
            .len()
            .min(self.data.len() - start)
            .min((self.limit - offset) as usize);
        out[..n].copy_from_slice(&self.data[start..start + n]);
        Ok(n)
    }
}
