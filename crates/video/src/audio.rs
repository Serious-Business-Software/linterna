//! `AudioDecoder`: the Vorbis sound track of one clip, decoded packet by packet from the shared Ogg demux with
//! `lewton`'s low-level headers and audio packets.

use std::panic::{AssertUnwindSafe, catch_unwind};

use audio::stream::PcmSource;

use lewton::audio::{PreviousWindowRight, read_audio_packet_generic};
use lewton::header::{
    IdentHeader, SetupHeader, read_header_comment, read_header_ident, read_header_setup,
};
use lewton::samples::InterleavedSamples;

use crate::bytes::ClipBytes;
use crate::cursor::BytesCursor;
use crate::demux::{PageState, Piece};
use crate::error::VideoError;
use crate::headers::scan;

/// The Vorbis sound track of one clip: its three header packets and then one audio packet at a time, read from
/// the clip's Ogg pages through the same demux as the video. A silent clip (no Vorbis stream) is an empty
/// decoder with sample rate 0 and 0 frames.
pub struct AudioDecoder {
    ident: Option<IdentHeader>,
    setup: Option<SetupHeader>,
    serial: u32,
    data_start: u64,
    cursor: BytesCursor<Box<dyn ClipBytes>>,
    page: Option<PageState>,
    join: Vec<u8>,
    bytes: Vec<u8>,
    pwr: PreviousWindowRight,
    frames: u64,
    packet: Vec<f32>,
    at: usize,
    position: u64,
    eof: bool,
    /// The generation `fill` is producing for, once it has seen one.
    fill_generation: Option<u64>,
    /// Interleaved stereo samples decoded but not yet pushed into the ring: at most one Vorbis packet.
    pending: Vec<f32>,
    /// The decoder reached the end of the sound track and the source does not loop.
    fill_ended: bool,
    /// `end()` was called on the source.
    fill_end_called: bool,
    /// Vorbis audio packets decoded.
    packets: u64,
}

impl AudioDecoder {
    /// Opens the Vorbis serial of `bytes`; a silent clip gives an empty decoder with rate 0. It reads the
    /// clip's page headers to find the last Vorbis granule (`frames`), then the three Vorbis headers.
    pub fn open(bytes: Box<dyn ClipBytes>) -> Result<AudioDecoder, VideoError> {
        let mut cursor = BytesCursor::new(bytes);
        let audio_serial = scan(&mut cursor)?.audio_serial;
        let mut decoder = AudioDecoder {
            ident: None,
            setup: None,
            serial: audio_serial.unwrap_or(0),
            data_start: 0,
            cursor,
            page: None,
            join: Vec::new(),
            bytes: Vec::new(),
            pwr: PreviousWindowRight::new(),
            frames: 0,
            packet: Vec::new(),
            at: 0,
            position: 0,
            eof: false,
            fill_generation: None,
            pending: Vec::new(),
            fill_ended: false,
            fill_end_called: false,
            packets: 0,
        };
        let Some(serial) = audio_serial else {
            decoder.eof = true;
            return Ok(decoder);
        };
        // One pass over the page headers for the longest sound track the last Vorbis granule declares.
        decoder.cursor.seek(0)?;
        let mut frames = 0u64;
        while decoder.cursor.next_page()?.is_some() {
            let state = PageState::parse(decoder.cursor.page())?;
            if state.serial == serial
                && let Some(granule) = state.granule
            {
                frames = granule;
            }
        }
        decoder.frames = frames;
        decoder.cursor.seek(0)?;
        decoder.page = None;
        let mut headers = Vec::with_capacity(3);
        for _ in 0..3 {
            if !decoder.next_packet()? {
                return Err(VideoError::Corrupt(
                    "the Vorbis headers are truncated".into(),
                ));
            }
            headers.push(decoder.bytes.clone());
        }
        let ident = read_header_ident(&headers[0])
            .map_err(|e| VideoError::Corrupt(format!("Vorbis identification header: {e}")))?;
        read_header_comment(&headers[1])
            .map_err(|e| VideoError::Corrupt(format!("Vorbis comment header: {e}")))?;
        let setup = read_header_setup(
            &headers[2],
            ident.audio_channels,
            (ident.blocksize_0, ident.blocksize_1),
        )
        .map_err(|e| VideoError::Corrupt(format!("Vorbis setup header: {e}")))?;
        decoder.data_start = decoder.cursor.position();
        decoder.page = None;
        decoder.ident = Some(ident);
        decoder.setup = Some(setup);
        Ok(decoder)
    }

    /// The sound track's sample rate in Hz, or 0 for a silent clip.
    pub fn sample_rate(&self) -> u32 {
        self.ident
            .as_ref()
            .map_or(0, |ident| ident.audio_sample_rate)
    }

    /// The sound track's channel count (1 or 2), or 0 for a silent clip.
    pub fn channels(&self) -> u8 {
        self.ident.as_ref().map_or(0, |ident| ident.audio_channels)
    }

    /// The sound track's length in stereo frames, from the last Vorbis granule; 0 for a silent clip.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// The bench's counters: Vorbis audio packets decoded and the Ogg pages this decoder read.
    pub(crate) fn bench_counts(&self) -> (u64, u64) {
        (self.packets, self.cursor.pages_read())
    }

    /// Associes the next complete packet of the Vorbis serial into `self.bytes`; false at the end of the clip.
    fn next_packet(&mut self) -> Result<bool, VideoError> {
        loop {
            if self.page.is_none() {
                if self.cursor.next_page()?.is_none() {
                    return Ok(false);
                }
                let state = PageState::parse(self.cursor.page())?;
                if state.serial != self.serial {
                    continue;
                }
                self.page = Some(state);
                self.join.clear();
            }
            let state = self.page.as_mut().expect("page");
            let Some(piece) = state.next_piece(self.cursor.page()) else {
                self.page = None;
                continue;
            };
            let packet = match piece {
                Piece::Whole(bytes) => bytes,
                Piece::Start(bytes) => {
                    self.join.clear();
                    self.join.extend_from_slice(bytes);
                    continue;
                }
                Piece::Middle(bytes) => {
                    self.join.extend_from_slice(bytes);
                    continue;
                }
                Piece::End(bytes) => {
                    self.join.extend_from_slice(bytes);
                    self.bytes.clear();
                    self.bytes.extend_from_slice(&self.join);
                    return Ok(true);
                }
            };
            self.bytes.clear();
            self.bytes.extend_from_slice(packet);
            return Ok(true);
        }
    }

    /// Decodes `self.bytes` into the stereo sample buffer `self.packet`, with a panic boundary.
    fn decode_packet(&mut self) -> Result<(), VideoError> {
        let (Some(ident), Some(setup)) = (self.ident.as_ref(), self.setup.as_ref()) else {
            return Ok(());
        };
        let decoded = catch_unwind(AssertUnwindSafe(|| {
            read_audio_packet_generic::<InterleavedSamples<f32>>(
                ident,
                setup,
                &self.bytes,
                &mut self.pwr,
            )
        }));
        self.packets += 1;
        let samples = match decoded {
            Ok(Ok(packet)) => packet.samples,
            Ok(Err(e)) => return Err(VideoError::Corrupt(format!("Vorbis packet: {e}"))),
            Err(_) => return Err(VideoError::Panicked("Vorbis decoder".into())),
        };
        self.packet.clear();
        match ident.audio_channels {
            1 => {
                for s in samples {
                    self.packet.push(s);
                    self.packet.push(s);
                }
            }
            _ => self
                .packet
                .extend_from_slice(&samples[..samples.len() & !1]),
        }
        self.at = 0;
        Ok(())
    }

    /// The sound track's length, unbounded when the granule was unknown.
    fn limit(&self) -> u64 {
        if self.frames == 0 {
            u64::MAX
        } else {
            self.frames
        }
    }

    /// Copies buffered stereo frames into `out` from frame `from`, at most `want - from` and never past the
    /// sound track's own length.
    fn deliver(&mut self, out: &mut [f32], from: usize, want: usize) -> usize {
        let limit = self.limit();
        if self.position >= limit {
            return 0;
        }
        let available = (self.packet.len() - self.at) / 2;
        let room = (limit - self.position).min(want as u64) as usize;
        let n = (want - from).min(available).min(room);
        if n == 0 {
            return 0;
        }
        out[from * 2..(from + n) * 2].copy_from_slice(&self.packet[self.at..self.at + n * 2]);
        self.at += n * 2;
        self.position += n as u64;
        n
    }

    /// Decodes up to `max_frames` stereo frames into `out` as interleaved left and right samples (mono
    /// duplicated), reusing the packet buffer; returns frames written, 0 at the end. At most one Vorbis packet
    /// is decoded per call. The packet stream may end a few frames before the granule's length: the rest is
    /// silence, so `read` delivers exactly `frames()` stereo frames in total.
    pub fn read(&mut self, out: &mut [f32], max_frames: usize) -> Result<usize, VideoError> {
        let want = max_frames.min(out.len() / 2);
        if want == 0 || self.ident.is_none() {
            return Ok(0);
        }
        let mut copied = self.deliver(out, 0, want);
        while copied < want && self.position < self.limit() && !self.eof {
            match self.next_packet() {
                Ok(true) => {}
                Ok(false) => {
                    self.eof = true;
                    break;
                }
                // Hand over what was already copied; the next call reports the wait.
                Err(VideoError::Pending(_)) if copied > 0 => break,
                Err(error) => return Err(error),
            }
            self.decode_packet()?;
            copied += self.deliver(out, copied, want);
            if !self.packet.is_empty() {
                break;
            }
            // A packet that decodes to nothing (the Vorbis priming packet) is passed over in the same call.
        }
        if copied < want && self.eof && self.position < self.limit() {
            let pad = (want - copied).min((self.limit() - self.position) as usize);
            out[copied * 2..(copied + pad) * 2].fill(0.0);
            self.position += pad as u64;
            copied += pad;
        }
        Ok(copied)
    }

    /// Fills `source` without blocking and returns the stereo frames pushed. It reads `source.generation()`;
    /// when that differs from the generation it last produced for (on the first call and whenever a new source
    /// or a host seek changes it), it seeks the decoder to `source.origin_sample()` and drops its pending
    /// samples, which belonged to the old origin. While the generation matches it keeps a pending remainder of
    /// at most one Vorbis packet and pushes it with the all-or-nothing `push_if(samples, generation)`; a push
    /// that takes nothing (a full ring, or a seek between the check and the push) leaves the samples pending
    /// for the next call. At the end of a looping source it starts the decoder over with the same generation;
    /// otherwise it calls `source.end()` once everything is pushed and stops until a new generation. A silent
    /// clip ends the source on its first fill.
    pub fn fill(&mut self, source: &PcmSource) -> Result<usize, VideoError> {
        let generation = source.generation();
        if self.fill_generation != Some(generation) {
            self.pending.clear();
            self.fill_ended = false;
            self.fill_end_called = false;
            if self.ident.is_none() {
                source.end();
                self.fill_end_called = true;
                self.fill_generation = Some(generation);
                return Ok(0);
            }
            // The generation is taken only once the seek lands, so a `Pending` seek goes on next time.
            self.seek(source.origin_sample())?;
            self.fill_generation = Some(generation);
        }
        if self.fill_end_called {
            return Ok(0);
        }
        let mut pushed = 0usize;
        loop {
            if self.pending.is_empty() {
                if self.fill_ended {
                    source.end();
                    self.fill_end_called = true;
                    break;
                }
                self.fill_decode(source)?;
                if self.pending.is_empty() {
                    continue;
                }
            }
            let sent = source.push_if(&self.pending, generation);
            if sent == 0 {
                break;
            }
            pushed += sent;
            self.pending.clear();
        }
        Ok(pushed / 2)
    }

    /// Reads at most one packet's worth of stereo frames into `pending`, starting the decoder over when a
    /// looping source reaches the end of the sound track and noting the end when it does not loop.
    fn fill_decode(&mut self, source: &PcmSource) -> Result<(), VideoError> {
        const FILL_FRAMES: usize = 8192;
        let mut buf = std::mem::take(&mut self.pending);
        buf.clear();
        buf.resize(2 * FILL_FRAMES, 0.0);
        let mut n = self.read(&mut buf, FILL_FRAMES)?;
        if n == 0 && source.looping() && self.frames > 0 {
            self.seek(0)?;
            n = self.read(&mut buf, FILL_FRAMES)?;
        }
        buf.truncate(n * 2);
        if n == 0 {
            self.fill_ended = true;
        }
        self.pending = buf;
        Ok(())
    }

    /// Seeks to stereo frame `frame`, clamped to `frames()`, dropping packets and samples up to it. A seek
    /// starts the sound track over and decodes forward to the frame, so it lands exactly on it.
    pub fn seek(&mut self, frame: u64) -> Result<(), VideoError> {
        if self.ident.is_none() {
            return Ok(());
        }
        let target = frame.min(self.frames);
        if target == self.position {
            return Ok(());
        }
        // Going forward reads on from here, so a seek cut short by `Pending` resumes instead of starting over.
        if target < self.position || self.eof {
            self.cursor.seek(self.data_start)?;
            self.page = None;
            self.join.clear();
            self.pwr = PreviousWindowRight::new();
            self.packet.clear();
            self.at = 0;
            self.position = 0;
            self.eof = false;
        }
        let mut scratch = [0.0f32; 512];
        while self.position < target {
            let want = (target - self.position).min(256) as usize;
            if self.read(&mut scratch, want)? == 0 {
                break;
            }
        }
        Ok(())
    }
}
