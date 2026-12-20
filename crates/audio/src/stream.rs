//! Ogg Vorbis sounds decoded a packet at a time while they play, so a long track is held in memory only as its
//! compressed bytes plus one decoded packet.

use crate::sound::{AudioError, SoundData, to_stereo};
use lewton::{inside_ogg::OggStreamReader, samples::InterleavedSamples};
use std::{
    collections::VecDeque,
    io::Cursor,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
    },
};

type Reader = OggStreamReader<Cursor<Arc<[u8]>>>;

/// The largest number of decoded samples a `StreamDecoder` holds: one Vorbis packet (at most 8192 frames) of two
/// channels after downmixing.
pub const MAX_BUFFERED_SAMPLES: usize = 8192 * 2;

/// The most frames one compressed byte can stand for: a Vorbis packet is at least a byte and decodes to at most
/// 4096 frames, so a stream longer than this many frames per byte is lying about its length.
const MAX_FRAMES_PER_BYTE: u64 = 4096;

/// The most stereo frames a directed source buffers ahead: about 170 ms at 48 kHz.
pub const MAX_DIRECTED_FRAMES: usize = 8192;

/// The next source generation, process-wide, so two sources (or a seek) never share one.
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

fn next_generation() -> u64 {
    NEXT_GENERATION.fetch_add(1, Ordering::Relaxed)
}

/// One directed source's shared state: a bounded FIFO ring of interleaved stereo samples, the logical start
/// position, the generation a producer checks and the pause, looping and end flags.
struct Ring {
    sample_rate: u32,
    frames: u64,
    buf: VecDeque<f32>,
    origin: u64,
    consumed: u64,
    generation: u64,
    paused: bool,
    looping: bool,
    ended: bool,
}

/// A bounded, seekable stereo PCM ring shared by a producer (the video host on its own thread on native, the
/// browser pump on the web) and one directed voice in the `Mixer`. Cloning shares the same ring. The ring never
/// wraps by itself: looping is the producer's job, so a loop has no gap and no generation change.
#[derive(Clone)]
pub struct PcmSource {
    inner: Arc<Mutex<Ring>>,
}

const RING_SAMPLES: usize = 2 * MAX_DIRECTED_FRAMES;

impl PcmSource {
    /// A source starting at stereo frame 0; its `generation` is unique across the process.
    pub fn new(sample_rate: u32, frames: u64) -> PcmSource {
        PcmSource::new_at(sample_rate, frames, 0)
    }

    /// A source whose stream starts at stereo frame `start` (clamped to `frames`), with an empty buffer and a
    /// fresh unique `generation`, so even a producer that knew the previous source sees a change.
    pub fn new_at(sample_rate: u32, frames: u64, start: u64) -> PcmSource {
        PcmSource {
            inner: Arc::new(Mutex::new(Ring {
                sample_rate,
                frames,
                buf: VecDeque::with_capacity(RING_SAMPLES),
                origin: start.min(frames),
                consumed: 0,
                generation: next_generation(),
                paused: false,
                looping: false,
                ended: false,
            })),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Ring> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The source's sample rate in Hz.
    pub fn sample_rate(&self) -> u32 {
        self.lock().sample_rate
    }

    /// Total stereo frames in one pass of the clip, 0 when unknown.
    pub fn frames(&self) -> u64 {
        self.lock().frames
    }

    /// Interleaved stereo samples currently buffered (0 to `2 * MAX_DIRECTED_FRAMES`).
    pub fn buffered(&self) -> usize {
        self.lock().buf.len()
    }

    /// Interleaved stereo sample slots free for `push`.
    pub fn free(&self) -> usize {
        RING_SAMPLES - self.lock().buf.len()
    }

    /// Appends interleaved stereo samples into free space; returns samples taken (0 when full or ended).
    pub fn push(&self, samples: &[f32]) -> usize {
        let mut ring = self.lock();
        if ring.ended {
            return 0;
        }
        let take = samples.len().min(RING_SAMPLES - ring.buf.len());
        ring.buf.extend(samples[..take].iter().copied());
        take
    }

    /// The all-or-nothing producer step: under one lock it checks the generation and the free space and only
    /// then appends ALL of `samples`; otherwise it takes nothing and returns 0.
    pub fn push_if(&self, samples: &[f32], generation: u64) -> usize {
        let mut ring = self.lock();
        if ring.ended
            || ring.generation != generation
            || RING_SAMPLES - ring.buf.len() < samples.len()
        {
            return 0;
        }
        ring.buf.extend(samples.iter().copied());
        samples.len()
    }

    /// The mixer's read: pops up to `out.len()` interleaved samples into `out`, advances `consumed`, fills
    /// silence on underrun and returns the samples written; 0 once ended and drained.
    pub fn read(&self, out: &mut [f32]) -> usize {
        let samples = out.len() & !1;
        if samples == 0 {
            return 0;
        }
        let mut ring = self.lock();
        if ring.ended && ring.buf.is_empty() {
            return 0;
        }
        let take = samples.min(ring.buf.len());
        for (dst, src) in out[..take].iter_mut().zip(ring.buf.drain(..take)) {
            *dst = src;
        }
        out[take..samples].fill(0.0);
        ring.consumed += (samples / 2) as u64;
        samples
    }

    /// Clears the buffer, sets `origin_sample` to `frame` (clamped to `frames`), resets `consumed` to 0, clears
    /// `ended` and bumps the generation so a producer notices.
    pub fn seek(&self, frame: u64) {
        let mut ring = self.lock();
        ring.buf.clear();
        ring.origin = frame.min(ring.frames);
        ring.consumed = 0;
        ring.ended = false;
        ring.generation = next_generation();
    }

    /// `origin_sample + consumed` in stereo frames; can exceed `frames` on a looping source.
    pub fn position(&self) -> u64 {
        let ring = self.lock();
        ring.origin + ring.consumed
    }

    /// The sample the empty buffer logically starts at; equal to `position()` right after a seek.
    pub fn origin_sample(&self) -> u64 {
        self.lock().origin
    }

    /// Unique across all sources and seeks (a process-wide `AtomicU64`).
    pub fn generation(&self) -> u64 {
        self.lock().generation
    }

    /// Stops the voice reading without dropping the buffer.
    pub fn pause(&self) {
        self.lock().paused = true;
    }

    /// Lets the voice read again.
    pub fn resume(&self) {
        self.lock().paused = false;
    }

    /// Whether the voice is paused.
    pub fn paused(&self) -> bool {
        self.lock().paused
    }

    /// Sets whether the producer should loop.
    pub fn set_looping(&self, looping: bool) {
        self.lock().looping = looping;
    }

    /// Whether the producer should loop.
    pub fn looping(&self) -> bool {
        self.lock().looping
    }

    /// The producer reached the end without looping: play out what is buffered, then the source is ended.
    pub fn end(&self) {
        self.lock().ended = true;
    }

    /// Whether the producer ended the source.
    pub fn ended(&self) -> bool {
        self.lock().ended
    }
}

/// A compressed Ogg Vorbis sound, checked and measured at load but not decoded.
#[derive(Debug)]
pub struct StreamedSound {
    bytes: Arc<[u8]>,
    sample_rate: u32,
    source_channels: u16,
    frames: u64,
}

fn open(bytes: &Arc<[u8]>) -> Result<Reader, AudioError> {
    let opened = catch_unwind(|| OggStreamReader::new(Cursor::new(Arc::clone(bytes))));
    match opened {
        Ok(Ok(reader)) => Ok(reader),
        Ok(Err(e)) => Err(AudioError::Decode(e.to_string())),
        Err(_) => Err(AudioError::Decode("OGG decoder panicked".into())),
    }
}

/// The granule position of the last Ogg page that has one: the stream's length in frames. Walks the pages from
/// the start, so a capture pattern inside packet data is never mistaken for a page.
pub fn ogg_length(bytes: &[u8]) -> Option<u64> {
    let (mut at, mut last) = (0usize, None);
    while let Some(head) = bytes.get(at..at + 27) {
        if &head[..4] != b"OggS" {
            break;
        }
        let segments = usize::from(head[26]);
        let Some(table) = bytes.get(at + 27..at + 27 + segments) else {
            break;
        };
        let granule = u64::from_le_bytes(head[6..14].try_into().ok()?);
        if granule != u64::MAX {
            last = Some(granule);
        }
        at += 27 + segments + table.iter().map(|&s| usize::from(s)).sum::<usize>();
    }
    last
}

impl StreamedSound {
    /// Reads the Vorbis headers and the stream length from Ogg Vorbis `bytes`, without decoding any audio.
    pub fn from_ogg(bytes: impl Into<Arc<[u8]>>) -> Result<StreamedSound, AudioError> {
        let bytes = bytes.into();
        let reader = open(&bytes)?;
        let (rate, ch) = (
            reader.ident_hdr.audio_sample_rate,
            reader.ident_hdr.audio_channels,
        );
        let frames = ogg_length(&bytes).unwrap_or(0);
        if rate == 0 || ch == 0 || frames == 0 {
            return Err(AudioError::Decode("empty or zero-rate audio stream".into()));
        }
        let most = (bytes.len() as u64).saturating_mul(MAX_FRAMES_PER_BYTE);
        if frames > most || usize::try_from(frames).is_err() {
            return Err(AudioError::Decode(format!(
                "OGG stream claims {frames} frames in {} bytes",
                bytes.len()
            )));
        }
        Ok(StreamedSound {
            bytes,
            sample_rate: rate,
            source_channels: u16::from(ch),
            frames,
        })
    }
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    /// Channels per decoded frame: 1 or 2 (more are mixed down to stereo, as `decode_ogg` does).
    pub fn channels(&self) -> u16 {
        self.source_channels.min(2)
    }
    /// The length in frames, from the last page's granule position.
    pub fn frames(&self) -> u64 {
        self.frames
    }
    pub fn seconds(&self) -> f64 {
        self.frames as f64 / f64::from(self.sample_rate)
    }
    /// The size of the compressed bytes this sound keeps.
    pub fn compressed_len(&self) -> usize {
        self.bytes.len()
    }
    /// A decoder from the start; a looping one starts over at the end, so it never runs out.
    pub fn decoder(self: &Arc<Self>, looping: bool) -> Result<StreamDecoder, AudioError> {
        Ok(StreamDecoder {
            reader: Some(open(&self.bytes)?),
            sound: Arc::clone(self),
            packet: Vec::new(),
            at: 0,
            emitted: 0,
            looping,
        })
    }
    /// Decodes the whole sound into memory, exactly `frames()` long.
    pub fn decode_all(self: &Arc<Self>) -> Result<SoundData, AudioError> {
        let mut dec = self.decoder(false)?;
        let mut samples = Vec::new();
        while let Some(frame) = dec.next_frame() {
            samples.extend_from_slice(&frame[..usize::from(self.channels())]);
        }
        if samples.is_empty() {
            return Err(AudioError::Decode("OGG stream has no audio".into()));
        }
        Ok(SoundData {
            sample_rate: self.sample_rate,
            channels: self.channels(),
            samples: samples.into(),
        })
    }
}

/// Plays a `StreamedSound` from its compressed bytes, decoding one packet whenever the last is used up.
pub struct StreamDecoder {
    sound: Arc<StreamedSound>,
    reader: Option<Reader>,
    packet: Vec<f32>,
    at: usize,
    emitted: u64,
    looping: bool,
}

impl StreamDecoder {
    pub fn sound(&self) -> &Arc<StreamedSound> {
        &self.sound
    }
    pub fn is_looping(&self) -> bool {
        self.looping
    }
    /// Decoded samples held but not yet read: never more than `MAX_BUFFERED_SAMPLES`.
    pub fn buffered(&self) -> usize {
        self.packet.len() - self.at
    }

    /// The next packet's interleaved samples, or `None` at the end, on an error or panic, or when a chained
    /// stream changes its rate or channel count.
    fn decode_packet(&mut self) -> Option<Vec<f32>> {
        let reader = self.reader.as_mut()?;
        let read = catch_unwind(AssertUnwindSafe(|| {
            reader.read_dec_packet_generic::<InterleavedSamples<f32>>()
        }));
        let (rate, ch) = (
            reader.ident_hdr.audio_sample_rate,
            reader.ident_hdr.audio_channels,
        );
        let same = rate == self.sound.sample_rate && u16::from(ch) == self.sound.source_channels;
        match read {
            Ok(Ok(Some(p))) if same && p.samples.len() % usize::from(ch) == 0 => Some(p.samples),
            _ => None,
        }
    }

    /// Decodes the next packet into the buffer, starting over at the end when looping. False at the end.
    fn refill(&mut self) -> bool {
        let ch = usize::from(self.sound.source_channels);
        loop {
            if self.emitted >= self.sound.frames {
                self.reader = None;
            }
            let Some(raw) = self.decode_packet() else {
                if !self.looping || self.emitted == 0 {
                    self.reader = None;
                    return false;
                }
                self.emitted = 0;
                self.reader = open(&self.sound.bytes).ok();
                continue;
            };
            let room = usize::try_from(self.sound.frames - self.emitted).unwrap_or(usize::MAX);
            let mut raw = if ch > 2 { to_stereo(ch, &raw) } else { raw };
            raw.truncate(room.saturating_mul(ch.min(2)));
            if raw.is_empty() {
                continue;
            }
            self.emitted += (raw.len() / ch.min(2)) as u64;
            self.packet = raw;
            self.at = 0;
            return true;
        }
    }

    /// The next frame as `[left, right]` (a mono sound gives the same sample twice), or `None` at the end.
    pub fn next_frame(&mut self) -> Option<[f32; 2]> {
        if self.at >= self.packet.len() && !self.refill() {
            return None;
        }
        let ch = usize::from(self.sound.channels());
        let Some(f) = self.packet.get(self.at..self.at + ch) else {
            self.reader = None;
            self.packet.clear();
            self.at = 0;
            return None;
        };
        self.at += ch;
        let clean = |s: f32| crate::sound::clamp_finite(s, -1.0, 1.0);
        Some([clean(f[0]), clean(f[ch - 1])])
    }

    /// Fills `out` with interleaved frames of `channels()` samples, returning how many samples were written: all
    /// of `out` unless a sound that does not loop ends.
    pub fn read(&mut self, out: &mut [f32]) -> usize {
        let ch = usize::from(self.sound.channels());
        let mut n = 0;
        for frame in out.chunks_exact_mut(ch) {
            let Some(f) = self.next_frame() else { break };
            frame[0] = f[0];
            frame[ch - 1] = f[1];
            n += ch;
        }
        n
    }
}
