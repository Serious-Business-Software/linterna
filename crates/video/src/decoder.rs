//! `VideoDecoder`: one Ogg Theora clip decoded to Y, Cb and Cr planes by display frame index.

use std::panic::{AssertUnwindSafe, catch_unwind};

use oxideav_theora::{FrameDecoder, SetupHeaderTables, TheoraIdentHeader};

use crate::bytes::ClipBytes;
use crate::cursor::BytesCursor;
use crate::demux::{PageState, Piece};
use crate::error::VideoError;
use crate::headers::{ClipHeaders, Headers, scan};
use crate::plane::{ChromaFormat, PlaneFrame};
use crate::ycbcr::rgba;

/// The decoding state of one clip: the frame decoder with its references, the display frame index it holds
/// and the packet being joined across pages.
struct Play {
    frames: FrameDecoder,
    current: Option<u32>,
    next_frame: u32,
    produced_in_page: bool,
    join: Vec<u8>,
    /// Theora packets decoded, and how many of them while replaying from a keyframe after a seek.
    packets: u64,
    seek_decodes: u64,
    /// True from a keyframe restart until the target frame is held.
    seeking: bool,
}

impl Play {
    /// Decodes one Theora packet into the previous reference. A zero-byte packet before any picture is a
    /// leading duplicate marker and yields no display frame; after a picture it yields a duplicate of it. A
    /// panic inside the decoder is caught and reported as `Panicked`, never propagated.
    fn consume(&mut self, packet: &[u8]) -> Result<(), VideoError> {
        if packet.is_empty() && self.current.is_none() {
            return Ok(());
        }
        // SAFETY: the closure only borrows the decoder for the duration of the call; a panic leaves the
        // decoder's references possibly half-updated, which the error result discards.
        let decoded = catch_unwind(AssertUnwindSafe(|| {
            self.frames.decode_frame_in_place(packet)
        }));
        match decoded {
            Ok(Ok(_)) => {
                let index = self.next_frame;
                self.current = Some(index);
                self.next_frame = index.saturating_add(1);
                self.produced_in_page = true;
                self.packets += 1;
                if self.seeking {
                    self.seek_decodes += 1;
                }
                Ok(())
            }
            Ok(Err(e)) => Err(VideoError::Corrupt(format!("Theora packet: {e}"))),
            Err(_) => Err(VideoError::Panicked("Theora decoder".into())),
        }
    }
}

/// One Ogg Theora clip decoded by display frame index. `open` reads the header pages only; `frame_planes`
/// decodes forward from where it is, or seeks to the nearest keyframe at or before the target and decodes
/// forward, and never reads a whole clip at once.
pub struct VideoDecoder {
    clip: ClipHeaders,
    theora: TheoraIdentHeader,
    setup: Box<SetupHeaderTables>,
    video_serial: u32,
    data_start: u64,
    cursor: BytesCursor<Box<dyn ClipBytes>>,
    page: Option<PageState>,
    skip_to_last: bool,
    eof: bool,
    /// The keyframe at the head of the group being decoded: its frame index and page offset.
    gop: (u32, u64),
    /// Target, keyframe frame and keyframe page offset to replay after a `Pending` read.
    resume: Option<(u32, u32, u64)>,
    /// Keyframe restarts made: each one is a keyframe seek.
    seeks: u64,
    /// Planes of the last `frame_planes` call, reused by `frame`.
    scratch: PlaneFrame,
    play: Play,
}

impl VideoDecoder {
    /// Opens `bytes` by reading only the header pages (`read_headers`); no hash, no scan to the end and no
    /// frame decode. `headers().frames` stays 0 until the decoder reaches the end of the clip.
    pub fn open(bytes: Box<dyn ClipBytes>) -> Result<VideoDecoder, VideoError> {
        let mut cursor = BytesCursor::new(bytes);
        let headers = scan(&mut cursor)?;
        let data_start = cursor.position();
        let Headers {
            clip,
            theora,
            setup,
            video_serial,
            ..
        } = headers;
        let frames = FrameDecoder::new(theora.clone(), (*setup).clone())
            .map_err(|e| VideoError::Corrupt(format!("Theora decoder: {e}")))?;
        Ok(VideoDecoder {
            clip,
            theora,
            setup,
            video_serial,
            data_start,
            cursor,
            page: None,
            skip_to_last: false,
            eof: false,
            gop: (0, data_start),
            resume: None,
            seeks: 0,
            scratch: PlaneFrame::default(),
            play: Play {
                frames,
                current: None,
                next_frame: 0,
                produced_in_page: false,
                join: Vec::new(),
                packets: 0,
                seek_decodes: 0,
                seeking: false,
            },
        })
    }

    /// The clip's header facts; `frames` is 0 until the decoder reaches the end of the clip.
    pub fn headers(&self) -> &ClipHeaders {
        &self.clip
    }

    /// The display frame the decoder holds, once one has been decoded.
    pub fn current_frame(&self) -> Option<u32> {
        self.play.current
    }

    /// The bench's counters: Theora packets decoded, keyframe restarts (keyframe seeks), the packets decoded
    /// while replaying from a keyframe, and the Ogg pages this decoder read.
    pub(crate) fn bench_counts(&self) -> (u64, u64, u64, u64) {
        (
            self.play.packets,
            self.seeks,
            self.play.seek_decodes,
            self.cursor.pages_read(),
        )
    }

    /// Decodes display frame `frame` into `out` as top-down 8-bit planes, reusing `out`'s buffers. A frame at
    /// or past the end of the clip clamps to the last display frame. A `Pending` byte read commits nothing:
    /// the frame the decoder held before the call stays current, and the next call replays from the nearest
    /// keyframe at or before the target.
    pub fn frame_planes(&mut self, frame: u32, out: &mut PlaneFrame) -> Result<(), VideoError> {
        let before = (self.play.current, self.play.next_frame, self.clip.frames);
        match self.fill(frame, out) {
            Err(VideoError::Pending(why)) => {
                (self.play.current, self.play.next_frame, self.clip.frames) = before;
                if self.resume.is_none() {
                    let (keyframe, page_at) = self.keyframe_page(frame).unwrap_or(self.gop);
                    self.resume = Some((frame, keyframe, page_at));
                }
                Err(VideoError::Pending(why))
            }
            other => other,
        }
    }

    /// Decodes display frame `frame` into `out` as RGBA8 (`width * height * 4`, alpha 255), reusing `out`'s
    /// allocation: `frame_planes` followed by the integer BT.601 conversion. A frame at or past the end of the
    /// clip clamps to the last display frame.
    pub fn frame(&mut self, frame: u32, out: &mut Vec<u8>) -> Result<(), VideoError> {
        let mut planes = std::mem::take(&mut self.scratch);
        let decoded = self.frame_planes(frame, &mut planes);
        rgba(&planes, out);
        self.scratch = planes;
        decoded
    }

    fn fill(&mut self, frame: u32, out: &mut PlaneFrame) -> Result<(), VideoError> {
        if let Some((_, keyframe, page_at)) = self.resume.take() {
            self.restart(keyframe, page_at)?;
        }
        if self.play.current.is_some_and(|current| current > frame) {
            let (keyframe, page_at) = self.keyframe_page(frame)?;
            self.restart(keyframe, page_at)?;
        }
        if self.play.current != Some(frame) && !(self.eof && self.play.current.is_some()) {
            self.decode_to(frame)?;
        }
        self.play.seeking = false;
        if self.play.current.is_none() {
            return Err(VideoError::Corrupt("the clip has no video frames".into()));
        }
        self.crop(out)
    }

    /// Decodes packets of this stream until display frame `target` is held or the clip ends.
    fn decode_to(&mut self, target: u32) -> Result<(), VideoError> {
        loop {
            if self.play.current.is_some_and(|current| current >= target) || self.eof {
                return Ok(());
            }
            let Some(mut state) = self.page else {
                if self.cursor.next_page()?.is_none() {
                    self.eof = true;
                    self.clip.frames = self.play.next_frame;
                    return Ok(());
                }
                self.open_page()?;
                continue;
            };
            match state.next_piece(self.cursor.page()) {
                None => {
                    self.close_page(state)?;
                    self.page = None;
                }
                Some(piece) => {
                    if state.serial == self.video_serial {
                        match piece {
                            Piece::Whole(bytes) => self.play.consume(bytes)?,
                            Piece::Start(bytes) => {
                                self.play.join.clear();
                                self.play.join.extend_from_slice(bytes);
                            }
                            Piece::Middle(bytes) => self.play.join.extend_from_slice(bytes),
                            Piece::End(bytes) => {
                                self.play.join.extend_from_slice(bytes);
                                let joined = std::mem::take(&mut self.play.join);
                                let outcome = self.play.consume(&joined);
                                self.play.join = joined;
                                self.play.join.clear();
                                outcome?;
                            }
                        }
                    }
                    self.page = Some(state);
                }
            }
        }
    }

    /// Parses the page the cursor has just read; after a seek the keyframe page is cut to its last packet.
    fn open_page(&mut self) -> Result<(), VideoError> {
        let page = self.cursor.page();
        let mut state = PageState::parse(page)?;
        if state.serial == self.video_serial && self.skip_to_last {
            state.seek_last_packet(page);
            self.skip_to_last = false;
        }
        self.play.produced_in_page = false;
        self.page = Some(state);
        Ok(())
    }

    /// Aligns the display frame counter with the page's granule after the page's packets were decoded.
    fn close_page(&mut self, state: PageState) -> Result<(), VideoError> {
        if state.serial == self.video_serial
            && self.play.produced_in_page
            && let Some(granule) = state.granule
        {
            let index = self
                .theora
                .frame_index_from_granule_position(granule)
                .map_err(|e| VideoError::Corrupt(format!("Theora granule position: {e}")))?;
            let index = u32::try_from(index).map_err(|_| {
                VideoError::LimitExceeded(format!("Theora frame index {index} is out of range"))
            })?;
            self.play.current = Some(index);
            self.play.next_frame = index + 1;
        }
        self.play.produced_in_page = false;
        Ok(())
    }

    /// The latest Theora keyframe page at or before `target`, as its frame index and page offset.
    fn keyframe_page(&mut self, target: u32) -> Result<(u32, u64), VideoError> {
        self.cursor.seek(self.data_start)?;
        let mut best = (0u32, self.data_start);
        while self.cursor.next_page()?.is_some() {
            let state = PageState::parse(self.cursor.page())?;
            if state.serial != self.video_serial {
                continue;
            }
            let Some(granule) = state.granule else {
                continue;
            };
            let Ok(index) = self.theora.frame_index_from_granule_position(granule) else {
                continue;
            };
            if index > u64::from(target) {
                break;
            }
            if self
                .theora
                .split_granule_position(granule)
                .is_ok_and(|split| split.frames_since_keyframe == 0)
            {
                best = (index as u32, self.cursor.page_at());
            }
        }
        Ok(best)
    }

    /// Moves to a keyframe page with a fresh frame decoder, so the next packets decode from that keyframe.
    fn restart(&mut self, keyframe: u32, page_at: u64) -> Result<(), VideoError> {
        self.cursor.seek(page_at)?;
        self.play.frames = FrameDecoder::new(self.theora.clone(), (*self.setup).clone())
            .map_err(|e| VideoError::Corrupt(format!("Theora decoder: {e}")))?;
        self.play.current = None;
        self.play.next_frame = keyframe;
        self.play.produced_in_page = false;
        self.play.join.clear();
        self.page = None;
        self.skip_to_last = true;
        self.eof = false;
        self.gop = (keyframe, page_at);
        self.play.seeking = true;
        self.seeks += 1;
        Ok(())
    }

    /// Copies the picture the decoder holds into `out`, cropped to the display size and flipped top-down.
    fn crop(&self, out: &mut PlaneFrame) -> Result<(), VideoError> {
        let store = self.play.frames.reference_store();
        let chroma = ChromaFormat::of(self.theora.pf);
        let (sx, sy) = chroma.subsampling();
        let y_dims = self.theora.picture_plane_dims().0;
        let (px, py) = (self.theora.picx as usize, self.theora.picy as usize);
        let (w, h) = (y_dims.width as usize, y_dims.height as usize);
        let y = (px, py, w, h);
        let c = (px / sx, py / sy, w.div_ceil(sx), h.div_ceil(sy));
        let (sy_w, sc_w) = (store.dims_y.width as usize, store.dims_c.width as usize);
        crop_plane(&store.previous_y, sy_w, y, &mut out.y)?;
        crop_plane(&store.previous_cb, sc_w, c, &mut out.u)?;
        crop_plane(&store.previous_cr, sc_w, c, &mut out.v)?;
        out.width = w as u16;
        out.height = h as u16;
        out.chroma = chroma;
        Ok(())
    }
}

/// Copies the `(x, y, w, h)` window of a lower-left row-major plane into `out`, top-down.
fn crop_plane(
    src: &[u8],
    src_w: usize,
    (x, y, w, h): (usize, usize, usize, usize),
    out: &mut Vec<u8>,
) -> Result<(), VideoError> {
    if w == 0 || h == 0 || x + w > src_w || (y + h) * src_w > src.len() {
        return Err(VideoError::Corrupt(
            "the picture window is outside the decoded frame".into(),
        ));
    }
    out.clear();
    out.resize(w * h, 0);
    for row in 0..h {
        let start = (y + row) * src_w + x;
        let dst = (h - 1 - row) * w;
        out[dst..dst + w].copy_from_slice(&src[start..start + w]);
    }
    Ok(())
}
