//! A `Pending` byte read commits nothing: the retried call replays from the keyframe and decodes exactly.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use video::{ClipBytes, PlaneFrame, VideoDecoder, VideoError};

const CLIP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/intro.ogv");
const FRAMES: u32 = 48;

/// Clip bytes served up to a fetch gate; reads at or past the gate are `Pending` until it is opened.
#[derive(Debug)]
struct Gated {
    data: Vec<u8>,
    gate: Arc<AtomicU64>,
}

impl ClipBytes for Gated {
    fn len(&self) -> u64 {
        self.data.len() as u64
    }

    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError> {
        let gate = self.gate.load(Ordering::SeqCst);
        if offset >= gate {
            return Err(VideoError::Pending(format!("byte {offset} is not fetched")));
        }
        let start = offset as usize;
        if start >= self.data.len() {
            return Ok(0);
        }
        let n = out
            .len()
            .min(self.data.len() - start)
            .min((gate - offset) as usize);
        out[..n].copy_from_slice(&self.data[start..start + n]);
        Ok(n)
    }
}

fn clip() -> Vec<u8> {
    std::fs::read(CLIP).unwrap_or_else(|e| panic!("reading {CLIP}: {e}"))
}

fn open(data: &[u8], gate: &Arc<AtomicU64>) -> VideoDecoder {
    let bytes = Gated {
        data: data.to_vec(),
        gate: gate.clone(),
    };
    VideoDecoder::open(Box::new(bytes)).unwrap()
}

/// Every display frame decoded straight through from an ungated source.
fn sequential(data: &[u8]) -> Vec<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    let gate = Arc::new(AtomicU64::new(u64::MAX));
    let mut decoder = open(data, &gate);
    let mut out = PlaneFrame::default();
    (0..FRAMES)
        .map(|frame| {
            decoder.frame_planes(frame, &mut out).unwrap();
            (out.y.clone(), out.u.clone(), out.v.clone())
        })
        .collect()
}

fn planes(out: &PlaneFrame) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    (out.y.clone(), out.u.clone(), out.v.clone())
}

#[test]
fn a_pending_page_commits_nothing_and_the_retry_decodes_exactly() {
    let data = clip();
    let straight = sequential(&data);
    // The header pages end at byte 6728; a gate at 18000 lets frames 0 to 23 decode and stops inside the
    // keyframe page of frame 24.
    let gate = Arc::new(AtomicU64::new(18_000));
    let mut decoder = open(&data, &gate);
    let mut out = PlaneFrame::default();
    for _ in 0..2 {
        let error = decoder.frame_planes(30, &mut out).unwrap_err();
        assert!(matches!(error, VideoError::Pending(_)), "{error:?}");
        assert_eq!(
            decoder.current_frame(),
            None,
            "a Pending read commits no frame"
        );
    }
    gate.store(u64::MAX, Ordering::SeqCst);
    decoder.frame_planes(30, &mut out).unwrap();
    assert_eq!(decoder.current_frame(), Some(30));
    assert_eq!(planes(&out), straight[30]);
    assert_eq!((out.width, out.height), (320, 180));
    decoder.frame_planes(31, &mut out).unwrap();
    assert_eq!(planes(&out), straight[31]);
}

#[test]
fn a_closed_gate_keeps_pending_and_commits_nothing() {
    let data = clip();
    let straight = sequential(&data);
    let gate = Arc::new(AtomicU64::new(18_000));
    let mut decoder = open(&data, &gate);
    let mut out = PlaneFrame::default();
    let error = decoder.frame_planes(30, &mut out).unwrap_err();
    assert!(matches!(error, VideoError::Pending(_)), "{error:?}");
    let error = decoder.frame_planes(24, &mut out).unwrap_err();
    assert!(matches!(error, VideoError::Pending(_)), "{error:?}");
    assert_eq!(decoder.current_frame(), None);
    gate.store(u64::MAX, Ordering::SeqCst);
    decoder.frame_planes(24, &mut out).unwrap();
    assert_eq!(decoder.current_frame(), Some(24));
    assert_eq!(planes(&out), straight[24]);
    decoder.frame_planes(30, &mut out).unwrap();
    assert_eq!(decoder.current_frame(), Some(30));
    assert_eq!(planes(&out), straight[30]);
    for frame in [23u32, 47, 0] {
        decoder.frame_planes(frame, &mut out).unwrap();
        assert_eq!(decoder.current_frame(), Some(frame));
        assert_eq!(planes(&out), straight[frame as usize], "frame {frame}");
    }
}

#[test]
fn a_pending_read_near_the_start_commits_nothing() {
    let data = clip();
    let straight = sequential(&data);
    // A gate at 6900 stops inside the very first video page.
    let gate = Arc::new(AtomicU64::new(6_900));
    let mut decoder = open(&data, &gate);
    let mut out = PlaneFrame::default();
    let error = decoder.frame_planes(5, &mut out).unwrap_err();
    assert!(matches!(error, VideoError::Pending(_)), "{error:?}");
    assert_eq!(decoder.current_frame(), None);
    gate.store(u64::MAX, Ordering::SeqCst);
    decoder.frame_planes(5, &mut out).unwrap();
    assert_eq!(decoder.current_frame(), Some(5));
    assert_eq!(planes(&out), straight[5]);
    assert_eq!(
        decoder.headers().frames,
        0,
        "the end of the clip was not read"
    );
}
