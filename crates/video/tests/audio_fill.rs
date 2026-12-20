//! `AudioDecoder::fill`: the Vorbis sound track pushed into a bounded `PcmSource` through `push_if`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use video::{AudioDecoder, ClipBytes, VideoError};

const CLIP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/intro.ogv");
const FRAMES: u64 = 96_000;
const RING_SAMPLES: usize = 2 * audio::stream::MAX_DIRECTED_FRAMES;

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

fn clip() -> Vec<u8> {
    std::fs::read(CLIP).unwrap_or_else(|e| panic!("reading {CLIP}: {e}"))
}

fn decoder() -> AudioDecoder {
    AudioDecoder::open(Box::new(Bytes(clip()))).unwrap()
}

/// The sound track read straight from a decoder, interleaved left and right: the reference for every fill test.
fn straight() -> Vec<f32> {
    let mut decoder = decoder();
    let mut all = Vec::new();
    let mut chunk = vec![0.0f32; 4096 * 2];
    loop {
        let n = decoder.read(&mut chunk, 4096).unwrap();
        if n == 0 {
            break;
        }
        all.extend_from_slice(&chunk[..n * 2]);
    }
    all
}

/// Fills and drains `source` until it is ended and drained, returning every sample read.
fn drain_filled(
    decoder: &mut AudioDecoder,
    source: &audio::stream::PcmSource,
    chunk: usize,
) -> Vec<f32> {
    let mut all = Vec::new();
    let mut out = vec![0.0f32; chunk * 2];
    loop {
        decoder.fill(source).unwrap();
        let n = source.read(&mut out);
        if n == 0 {
            break;
        }
        all.extend_from_slice(&out[..n]);
        assert!(source.buffered() <= RING_SAMPLES);
    }
    all
}

#[test]
fn fill_never_overfills_the_ring() {
    let mut decoder = decoder();
    let source = audio::stream::PcmSource::new(48_000, FRAMES);
    let pushed = decoder.fill(&source).unwrap();
    assert!(pushed > 7_000, "the first fill tops the ring up: {pushed}");
    assert!(source.buffered() <= RING_SAMPLES);
    assert_eq!(pushed, source.buffered() / 2);
    let again = decoder.fill(&source).unwrap();
    assert_eq!(
        again, 0,
        "a full ring takes nothing and fill does not block"
    );
    assert!(source.buffered() <= RING_SAMPLES);
    let mut out = vec![0.0f32; 2048 * 2];
    assert_eq!(source.read(&mut out), 4096);
    let before = source.buffered() / 2;
    let pushed = decoder.fill(&source).unwrap();
    assert!(pushed > 0, "room drained brings more samples: {pushed}");
    assert_eq!(source.buffered(), (before + pushed) * 2);
    assert!(source.buffered() <= RING_SAMPLES);
}

#[test]
fn filling_a_partially_full_ring_loses_no_samples() {
    let reference = straight();
    for chunk in [300usize, 512, 1024, 4096] {
        let mut decoder = decoder();
        let source = audio::stream::PcmSource::new(48_000, FRAMES);
        let all = drain_filled(&mut decoder, &source, chunk);
        assert!(all.len() >= reference.len(), "chunk {chunk}");
        assert!(
            all.len() - reference.len() < chunk * 2,
            "chunk {chunk}: only the final partial chunk is silence"
        );
        assert_eq!(
            &all[..reference.len()],
            &reference[..],
            "chunk {chunk} delivers every sample once"
        );
        assert!(source.ended(), "the end was signalled");
        assert_eq!(decoder.fill(&source).unwrap(), 0, "nothing follows the end");
        let mut out = vec![0.0f32; 64];
        assert_eq!(source.read(&mut out), 0);
    }
}

#[test]
fn the_pending_packet_waits_for_room_and_is_pushed_later() {
    let reference = straight();
    let mut decoder = decoder();
    let source = audio::stream::PcmSource::new(48_000, FRAMES);
    let first = decoder.fill(&source).unwrap();
    assert!(first > 0);
    assert_eq!(decoder.fill(&source).unwrap(), 0);
    assert_eq!(
        source.buffered(),
        first * 2,
        "nothing was added by the blocked fill"
    );
    let mut out = vec![0.0f32; 1000 * 2];
    assert_eq!(source.read(&mut out), 2000);
    assert_eq!(
        &out[..2000],
        &reference[..2000],
        "the ring's start is the track's start"
    );
    let more = decoder.fill(&source).unwrap();
    assert!(more > 0, "the waiting packet is pushed once there is room");
    assert_eq!(source.buffered(), (first + more - 1_000) * 2);
    assert!(source.buffered() <= RING_SAMPLES);
}

#[test]
fn looping_concatenates_two_passes_with_no_generation_change() {
    let reference = straight();
    let mut decoder = decoder();
    let source = audio::stream::PcmSource::new(48_000, FRAMES);
    source.set_looping(true);
    let generation = source.generation();
    let mut all = Vec::new();
    let mut out = vec![0.0f32; 700 * 2];
    while all.len() < reference.len() * 2 {
        decoder.fill(&source).unwrap();
        let n = source.read(&mut out);
        assert!(n > 0, "a looping source never ends");
        all.extend_from_slice(&out[..n]);
        assert!(source.buffered() <= RING_SAMPLES);
    }
    all.truncate(reference.len() * 2);
    assert_eq!(&all[..reference.len()], &reference[..], "first pass");
    assert_eq!(&all[reference.len()..], &reference[..], "second pass");
    assert_eq!(
        source.generation(),
        generation,
        "looping never bumps the generation"
    );
    assert!(!source.ended());
}

#[test]
fn a_generation_change_drops_pending_and_seeks_to_the_origin() {
    let reference = straight();
    let mut decoder = decoder();
    let source = audio::stream::PcmSource::new(48_000, FRAMES);
    assert!(decoder.fill(&source).unwrap() > 0);
    assert_eq!(
        decoder.fill(&source).unwrap(),
        0,
        "pending waits at a full ring"
    );
    source.seek(48_000);
    let mut out = vec![0.0f32; 700 * 2];
    let mut got = Vec::new();
    while got.len() < 2048 * 2 {
        decoder.fill(&source).unwrap();
        let n = source.read(&mut out);
        assert!(n > 0);
        got.extend_from_slice(&out[..n]);
    }
    got.truncate(2048 * 2);
    assert_eq!(
        &got[..],
        &reference[48_000 * 2..48_000 * 2 + 2048 * 2],
        "the fill restarts at the seeked origin, not at the old pending samples"
    );
}

#[test]
fn a_replaced_source_at_the_same_origin_starts_over() {
    let reference = straight();
    let mut decoder = decoder();
    let first = audio::stream::PcmSource::new_at(48_000, FRAMES, 1_000);
    let mut out = vec![0.0f32; 800 * 2];
    decoder.fill(&first).unwrap();
    assert_eq!(first.read(&mut out), 1600);
    assert_eq!(&out[..1600], &reference[1_000 * 2..1_000 * 2 + 1600]);
    // A second source at the same origin has a new generation, so the decoder seeks there again.
    let second = audio::stream::PcmSource::new_at(48_000, FRAMES, 1_000);
    assert_ne!(first.generation(), second.generation());
    let mut got = Vec::new();
    while got.len() < 800 * 2 {
        decoder.fill(&second).unwrap();
        let n = second.read(&mut out);
        if n == 0 {
            break;
        }
        got.extend_from_slice(&out[..n]);
    }
    assert_eq!(
        &got[..1_600],
        &reference[1_000 * 2..1_000 * 2 + 1_600],
        "the replaced source starts at its origin"
    );
    let mut out1 = vec![0.0f32; 32];
    assert!(
        first.read(&mut out1) > 0,
        "the old source still drains its ring"
    );
}

#[test]
fn a_concurrent_host_seek_is_followed_on_the_next_fill() {
    let reference = straight();
    let mut decoder = decoder();
    let source = audio::stream::PcmSource::new(48_000, FRAMES);
    let stop = Arc::new(AtomicBool::new(false));
    let seeker = {
        let (source, stop) = (source.clone(), stop.clone());
        thread::spawn(move || {
            let mut at = 0u64;
            while !stop.load(Ordering::Relaxed) {
                at = (at + 7_000) % 40_000;
                source.seek(at);
            }
        })
    };
    let mut out = vec![0.0f32; 512 * 2];
    for _ in 0..200 {
        decoder.fill(&source).unwrap();
        source.read(&mut out);
        assert!(source.buffered() <= RING_SAMPLES);
    }
    stop.store(true, Ordering::Relaxed);
    seeker.join().unwrap();
    source.seek(20_000);
    let mut got = Vec::new();
    while got.len() < 1024 * 2 {
        decoder.fill(&source).unwrap();
        let n = source.read(&mut out);
        assert!(n > 0);
        got.extend_from_slice(&out[..n]);
    }
    assert_eq!(
        &got[..1024 * 2],
        &reference[20_000 * 2..21_024 * 2],
        "after the last seek the fill produces from that origin"
    );
}

/// The committed clip with every Vorbis page dropped: a valid silent Theora-only clip.
fn silent_clip(clip: &[u8]) -> Vec<u8> {
    let mut vorbis = None;
    let mut pages = Vec::new();
    let mut at = 0usize;
    while at < clip.len() {
        assert_eq!(&clip[at..at + 4], b"OggS");
        let segments = usize::from(clip[at + 26]);
        let body: usize = clip[at + 27..at + 27 + segments]
            .iter()
            .map(|&l| usize::from(l))
            .sum();
        let total = 27 + segments + body;
        let serial =
            u32::from_le_bytes([clip[at + 14], clip[at + 15], clip[at + 16], clip[at + 17]]);
        if clip[at + 27 + segments..].starts_with(b"\x01vorbis") {
            vorbis = Some(serial);
        }
        pages.push((at, total, serial));
        at += total;
    }
    let vorbis = vorbis.expect("a Vorbis stream");
    let mut out = Vec::new();
    for (start, len, serial) in pages {
        if serial != vorbis {
            out.extend_from_slice(&clip[start..start + len]);
        }
    }
    out
}

#[test]
fn a_silent_clip_ends_the_source() {
    let mut decoder = AudioDecoder::open(Box::new(Bytes(silent_clip(&clip())))).unwrap();
    let source = audio::stream::PcmSource::new(48_000, 0);
    assert_eq!(decoder.fill(&source).unwrap(), 0);
    assert!(source.ended(), "a silent clip ends the source at once");
    assert_eq!(decoder.fill(&source).unwrap(), 0);
    let mut out = vec![0.0f32; 64];
    assert_eq!(source.read(&mut out), 0);
}
