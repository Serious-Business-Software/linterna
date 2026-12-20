//! `AudioDecoder`: the Vorbis sound track of the committed clip, decoded packet by packet from the Ogg demux.

use video::{AudioDecoder, ClipBytes, VideoError};

const CLIP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/intro.ogv");
const FRAMES: u64 = 96_000;
/// The first 2048 stereo frames one sample per line, recorded from this decoder (VP-15).
const FIRST_2048: &str = include_str!("audio_first_2048.csv");
/// `lewton` computes its windows and twiddles with the platform's math library, so platforms differ by a float
/// rounding step (at most 1.2e-7 between macOS arm64 and Linux x86-64 over this clip).
const TOLERANCE: f32 = 1e-6;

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

fn open(bytes: Vec<u8>) -> AudioDecoder {
    AudioDecoder::open(Box::new(Bytes(bytes))).unwrap()
}

/// Every stereo frame of the sound track, interleaved left and right.
fn read_all(decoder: &mut AudioDecoder) -> Vec<f32> {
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

fn rms(samples: &[f32], from: u64, to: u64) -> f32 {
    let part = &samples[(from * 2) as usize..(to * 2) as usize];
    (part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32).sqrt()
}

#[test]
fn the_committed_clip_has_a_48k_stereo_sound_track() {
    let mut decoder = open(clip());
    assert_eq!(decoder.sample_rate(), 48_000);
    assert_eq!(decoder.channels(), 2);
    assert_eq!(decoder.frames(), FRAMES, "the last Vorbis granule");
    let all = read_all(&mut decoder);
    assert_eq!(
        all.len(),
        FRAMES as usize * 2,
        "exactly the granule's stereo frames"
    );
    let mut out = vec![0.0f32; 256];
    assert_eq!(
        decoder.read(&mut out, 128).unwrap(),
        0,
        "nothing follows the end"
    );
}

#[test]
fn one_packet_is_decoded_per_call_at_most() {
    let mut decoder = open(clip());
    let mut out = vec![0.0f32; 8192 * 2];
    let first = decoder.read(&mut out, 8192).unwrap();
    assert!(first > 0 && first <= 8192);
    assert_eq!(
        decoder.read(&mut out, 0).unwrap(),
        0,
        "zero frames reads nothing"
    );
}

#[test]
fn the_first_2048_frames_match_the_recorded_reference() {
    let mut decoder = open(clip());
    let mut out = vec![0.0f32; 2048 * 2];
    let mut read = 0usize;
    while read < 2048 {
        let n = decoder.read(&mut out[read * 2..], 2048 - read).unwrap();
        assert!(n > 0, "the clip opens with audio");
        read += n;
    }
    let reference: Vec<f32> = FIRST_2048.lines().map(|l| l.parse().unwrap()).collect();
    assert_eq!(reference.len(), out.len());
    for (i, (got, want)) in out.iter().zip(reference).enumerate() {
        assert!(
            (got - want).abs() <= TOLERANCE,
            "sample {i}: {got}, recorded {want}"
        );
    }
    assert!(
        out.iter().any(|s| s.abs() > 0.05),
        "the beep starts at once"
    );
}

#[test]
fn the_beep_carries_far_more_energy_than_the_silence() {
    let all = read_all(&mut open(clip()));
    let beep = rms(&all, 0, 11_000);
    let silence = rms(&all, 12_000, 22_000);
    assert!(beep > 0.1, "the beep is loud: {beep}");
    assert!(
        beep > silence * 8.0,
        "beep {beep} against silence {silence}"
    );
    let second = rms(&all, 48_000, 59_000);
    assert!(second > 0.1, "the second beep is loud: {second}");
    assert!(second > rms(&all, 60_000, 95_000) * 8.0);
}

#[test]
fn seeking_lands_on_the_frame_and_matches_sequential_reading() {
    let all = read_all(&mut open(clip()));
    let mut decoder = open(clip());
    let mut out = vec![0.0f32; 2048 * 2];
    for target in [48_000u64, 1_000, 0, 95_872, 30_000, 47_999] {
        decoder.seek(target).unwrap();
        let mut read = 0usize;
        while read < 2048 {
            let n = decoder.read(&mut out[read * 2..], 2048 - read).unwrap();
            if n == 0 {
                break;
            }
            read += n;
        }
        let want = &all[target as usize * 2..];
        let take = read.min(want.len() / 2);
        assert!(take > 0, "seek({target}) leaves samples to read");
        assert_eq!(
            &out[..take * 2],
            &want[..take * 2],
            "seek({target}) matches sequential reading"
        );
    }
}

#[test]
fn an_out_of_range_seek_clamps_to_the_length() {
    let all = read_all(&mut open(clip()));
    let mut decoder = open(clip());
    let mut out = vec![0.0f32; 512 * 2];
    decoder.seek(999_999).unwrap();
    assert_eq!(
        decoder.read(&mut out, 512).unwrap(),
        0,
        "past the end reads nothing"
    );
    decoder.seek(FRAMES).unwrap();
    assert_eq!(decoder.read(&mut out, 512).unwrap(), 0);
    decoder.seek(95_000).unwrap();
    let n = decoder.read(&mut out, 512).unwrap();
    assert_eq!(n, 512);
    assert_eq!(&out[..1024], &all[95_000 * 2..95_512 * 2]);
    let mut tail = vec![0.0f32; 1024 * 2];
    let rest = decoder.read(&mut tail, 1024).unwrap();
    assert_eq!(rest, 488, "95000 + 512 + 488 = 96000");
    assert_eq!(&tail[..488 * 2], &all[95_512 * 2..]);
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
fn a_silent_clip_has_an_empty_audio_decoder() {
    let mut decoder = open(silent_clip(&clip()));
    assert_eq!(decoder.sample_rate(), 0);
    assert_eq!(decoder.channels(), 0);
    assert_eq!(decoder.frames(), 0);
    let mut out = vec![0.0f32; 512];
    assert_eq!(decoder.read(&mut out, 256).unwrap(), 0);
    decoder.seek(1_000).unwrap();
    assert_eq!(decoder.read(&mut out, 256).unwrap(), 0);
}
