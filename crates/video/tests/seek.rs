//! Seeking: decoding from the keyframe at or before a frame equals straight sequential decode byte for byte.

use video::{ChromaFormat, ClipBytes, PlaneFrame, VideoDecoder, VideoError};

const CLIP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/intro.ogv");
const FRAMES: u32 = 48;

/// Clip bytes held in memory.
#[derive(Debug)]
struct Bytes(Vec<u8>);

impl ClipBytes for Bytes {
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

fn open() -> VideoDecoder {
    let clip = std::fs::read(CLIP).unwrap_or_else(|e| panic!("reading {CLIP}: {e}"));
    VideoDecoder::open(Box::new(Bytes(clip))).unwrap()
}

/// Every display frame decoded straight through, as its three planes.
fn sequential() -> Vec<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    let mut decoder = open();
    let mut out = PlaneFrame::default();
    (0..FRAMES)
        .map(|frame| {
            decoder.frame_planes(frame, &mut out).unwrap();
            assert_eq!(decoder.current_frame(), Some(frame));
            (out.y.clone(), out.u.clone(), out.v.clone())
        })
        .collect()
}

fn same(frame: &PlaneFrame, straight: &(Vec<u8>, Vec<u8>, Vec<u8>)) -> bool {
    (&frame.y, &frame.u, &frame.v) == (&straight.0, &straight.1, &straight.2)
}

#[test]
fn seeking_forward_and_back_matches_sequential_decode() {
    let straight = sequential();
    let mut decoder = open();
    let mut out = PlaneFrame::default();
    decoder.frame_planes(30, &mut out).unwrap();
    assert_eq!(decoder.current_frame(), Some(30));
    assert!(same(&out, &straight[30]), "frame 30");
    decoder.frame_planes(5, &mut out).unwrap();
    assert_eq!(decoder.current_frame(), Some(5));
    assert!(same(&out, &straight[5]), "frame 5 seeked back to");
    decoder.frame_planes(40, &mut out).unwrap();
    assert_eq!(decoder.current_frame(), Some(40));
    assert!(same(&out, &straight[40]), "frame 40 after 5");
    decoder.frame_planes(40, &mut out).unwrap();
    assert!(same(&out, &straight[40]), "the same frame again");
    assert_eq!(decoder.current_frame(), Some(40));
}

#[test]
fn seeking_back_across_keyframes_matches_sequential_decode() {
    let straight = sequential();
    let mut decoder = open();
    let mut out = PlaneFrame::default();
    decoder.frame_planes(40, &mut out).unwrap();
    assert_eq!(
        decoder.headers().frames,
        0,
        "decoding to 40 stopped before the end of the clip"
    );
    for frame in [30u32, 24, 23, 0, 47, 46, 12] {
        decoder.frame_planes(frame, &mut out).unwrap();
        assert_eq!(decoder.current_frame(), Some(frame));
        assert!(same(&out, &straight[frame as usize]), "frame {frame}");
    }
}

#[test]
fn seeking_after_the_end_and_past_it() {
    let straight = sequential();
    let mut decoder = open();
    let mut out = PlaneFrame::default();
    decoder.frame_planes(1000, &mut out).unwrap();
    assert_eq!(decoder.current_frame(), Some(47));
    assert!(same(&out, &straight[47]), "clamped past the end");
    assert_eq!(decoder.headers().frames, FRAMES);
    decoder.frame_planes(12, &mut out).unwrap();
    assert_eq!(decoder.current_frame(), Some(12));
    assert!(same(&out, &straight[12]), "frame 12 after the end");
    decoder.frame_planes(999, &mut out).unwrap();
    assert_eq!(decoder.current_frame(), Some(47));
    assert!(same(&out, &straight[47]), "past the end again");
    assert_eq!((out.width, out.height), (320, 180));
    assert_eq!(out.chroma, ChromaFormat::C420);
    assert_eq!(out.y.len(), 320 * 180);
}

#[test]
fn a_fresh_decoder_on_any_frame_matches_sequential_decode() {
    let straight = sequential();
    for frame in [0u32, 1, 23, 24, 25, 47] {
        let mut decoder = open();
        let mut out = PlaneFrame::default();
        decoder.frame_planes(frame, &mut out).unwrap();
        assert_eq!(decoder.current_frame(), Some(frame));
        assert!(same(&out, &straight[frame as usize]), "fresh frame {frame}");
    }
}
