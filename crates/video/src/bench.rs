//! The headless video bench: deterministic operation counts and peak bytes on one clip, with wall times per
//! section. Counts are compared for equality against [`BUDGETS`]; wall times are printed and never asserted.

use std::time::{Duration, Instant};

use audio::stream::{MAX_DIRECTED_FRAMES, PcmSource};

use crate::audio::AudioDecoder;
use crate::bytes::ClipBytes;
use crate::caps::{MAX_OGG_PAGE_BYTES, READ_BUFFER};
use crate::decoder::VideoDecoder;
use crate::error::VideoError;
use crate::probe::probe;

/// The bench's operation counts and peak byte totals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BenchCounts {
    pub frames_decoded: u64,
    pub packets_decoded: u64,
    pub pages_read: u64,
    pub seek_keyframes: u64,
    pub seek_decodes: u64,
    pub audio_packets: u64,
    pub audio_frames_pushed: u64,
    pub peak_rgba_bytes: u64,
    pub peak_compressed_bytes: u64,
    pub peak_audio_bytes: u64,
}

/// The frozen bench budgets for the committed test clip: the counts the first measured run gave (compared for
/// equality) and the peak-byte bounds it stayed within (compared with `<=`).
pub const BUDGETS: BenchCounts = BenchCounts {
    frames_decoded: 48,
    packets_decoded: 144,
    pages_read: 258,
    seek_keyframes: 3,
    seek_decodes: 14,
    audio_packets: 114,
    audio_frames_pushed: 96_000,
    peak_rgba_bytes: 230_400,
    peak_compressed_bytes: 130_843,
    peak_audio_bytes: 65_536,
};

/// What one bench run measured: the counts and peaks with the wall time of each section.
#[derive(Clone, Debug)]
pub struct BenchReport {
    pub counts: BenchCounts,
    pub sections: Vec<(&'static str, Duration)>,
}

/// The clip's bytes shared by the bench's decoders.
#[derive(Clone, Debug)]
struct SliceBytes(std::sync::Arc<[u8]>);

impl ClipBytes for SliceBytes {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }

    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError> {
        let start = offset.min(self.0.len() as u64) as usize;
        if start >= self.0.len() {
            return Ok(0);
        }
        let n = out.len().min(self.0.len() - start);
        out[..n].copy_from_slice(&self.0[start..start + n]);
        Ok(n)
    }
}

/// Runs the probe, a sequential decode of every display frame, a run of seeks and a Vorbis fill into a bounded
/// `PcmSource` on `clip`. One decoder is open at a time, so `peak_compressed_bytes` is one decoder's streaming
/// buffers (the `READ_BUFFER` window plus the `MAX_OGG_PAGE_BYTES` page buffer), `peak_rgba_bytes` is the
/// largest RGBA buffer the bench holds and `peak_audio_bytes` is the directed ring's f32 bytes.
pub fn run(clip: &[u8]) -> Result<BenchReport, VideoError> {
    let mut sections = Vec::new();
    let mut counts = BenchCounts::default();
    let bytes = SliceBytes(std::sync::Arc::from(clip));
    let started = Instant::now();
    let probed = probe(&mut bytes.clone())?;
    sections.push(("probe", started.elapsed()));
    let mut rgba = Vec::new();
    let started = Instant::now();
    {
        let mut decoder = VideoDecoder::open(Box::new(bytes.clone()))?;
        for frame in 0..probed.frames {
            decoder.frame(frame, &mut rgba)?;
            counts.frames_decoded += 1;
            counts.peak_rgba_bytes = counts.peak_rgba_bytes.max(rgba.len() as u64);
        }
        sections.push(("decode", started.elapsed()));
        let started = Instant::now();
        for frame in [30u32, 5, 40, 0, 47] {
            decoder.frame(frame, &mut rgba)?;
            counts.peak_rgba_bytes = counts.peak_rgba_bytes.max(rgba.len() as u64);
        }
        sections.push(("seeks", started.elapsed()));
        let (packets, seeks, seek_decodes, pages) = decoder.bench_counts();
        counts.packets_decoded = packets;
        counts.seek_keyframes = seeks;
        counts.seek_decodes = seek_decodes;
        counts.pages_read += pages;
    }
    counts.peak_compressed_bytes = (READ_BUFFER + MAX_OGG_PAGE_BYTES) as u64;
    let started = Instant::now();
    {
        let mut decoder = AudioDecoder::open(Box::new(bytes.clone()))?;
        let source = PcmSource::new(decoder.sample_rate(), decoder.frames());
        let mut out = vec![0.0f32; 512 * 2];
        loop {
            counts.audio_frames_pushed += decoder.fill(&source)? as u64;
            if source.read(&mut out) == 0 {
                break;
            }
        }
        let (packets, pages) = decoder.bench_counts();
        counts.audio_packets = packets;
        counts.pages_read += pages;
    }
    counts.peak_audio_bytes = (2 * MAX_DIRECTED_FRAMES * std::mem::size_of::<f32>()) as u64;
    sections.push(("audio", started.elapsed()));
    Ok(BenchReport { counts, sections })
}
