//! `VideoDecoder`: one Ogg Theora clip decoded to Y, Cb and Cr planes by display frame index.

use std::panic::{AssertUnwindSafe, catch_unwind};

use oxideav_theora::{FrameDecoder, TheoraIdentHeader};

use crate::bytes::ClipBytes;
use crate::cursor::BytesCursor;
use crate::demux::{PageState, Piece};
use crate::error::VideoError;
use crate::headers::{ClipHeaders, Headers, scan};
use crate::plane::{ChromaFormat, PlaneFrame};

/// The frame decoder, the display frame index it holds and the packet being joined across pages.
struct Play {
    frames: FrameDecoder,
    current: Option<u32>,
    next_frame: u32,
    produced_in_page: bool,
    join: Vec<u8>,
}

impl Play {
    /// Decodes one Theora packet into the previous reference: a zero-byte packet is a leading duplicate marker
    /// before a picture and a duplicate of it after one, and a panic is caught and reported as `Panicked`.
    fn consume(&mut self, packet: &[u8]) -> Result<(), VideoError> {
        if packet.is_empty() && self.current.is_none() {
            return Ok(());
        }
        let decoded = catch_unwind(AssertUnwindSafe(|| {
            self.frames.decode_frame_in_place(packet)
        }));
        match decoded {
            Ok(Ok(_)) => {
                let index = self.next_frame;
                self.current = Some(index);
                self.next_frame = index.saturating_add(1);
                self.produced_in_page = true;
                Ok(())
            }
            Ok(Err(e)) => Err(VideoError::Corrupt(format!("Theora packet: {e}"))),
            Err(_) => Err(VideoError::Panicked("Theora decoder".into())),
        }
    }
}

/// One Ogg Theora clip decoded by display frame index. `open` reads the header pages only; `frame_planes`
/// decodes forward from where it is and never reads a whole clip at once.
pub struct VideoDecoder {
    clip: ClipHeaders,
    theora: TheoraIdentHeader,
    video_serial: u32,
    cursor: BytesCursor<Box<dyn ClipBytes>>,
    page: Option<PageState>,
    eof: bool,
    play: Play,
}

impl VideoDecoder {
    /// Opens `bytes` by reading only the header pages (`read_headers`); no hash, no scan to the end and no
    /// frame decode. `headers().frames` is 0 until the end of the clip is read.
    pub fn open(bytes: Box<dyn ClipBytes>) -> Result<VideoDecoder, VideoError> {
        let mut cursor = BytesCursor::new(bytes);
        let headers = scan(&mut cursor)?;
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
            video_serial,
            cursor,
            page: None,
            eof: false,
            play: Play {
                frames,
                current: None,
                next_frame: 0,
                produced_in_page: false,
                join: Vec::new(),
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

    /// Decodes display frame `frame` into `out` as top-down 8-bit planes, reusing `out`'s buffers; a frame at
    /// or past the end clamps to the last display frame.
    pub fn frame_planes(&mut self, frame: u32, out: &mut PlaneFrame) -> Result<(), VideoError> {
        if self.play.current.is_some_and(|current| current > frame) {
            return Err(VideoError::Corrupt(format!(
                "frame {frame} is behind the decoder's frame"
            )));
        }
        if self.play.current != Some(frame) && !(self.eof && self.play.current.is_some()) {
            self.decode_to(frame)?;
        }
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

    /// Parses the page the cursor has just read.
    fn open_page(&mut self) -> Result<(), VideoError> {
        let state = PageState::parse(self.cursor.page())?;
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

    /// Copies the picture the decoder holds into `out`, cropped to the display size and flipped top-down.
    fn crop(&self, out: &mut PlaneFrame) -> Result<(), VideoError> {
        let store = self.play.frames.reference_store();
        let chroma = ChromaFormat::of(self.theora.pf);
        let (sx, sy) = chroma.subsampling();
        let (y_dims, c_dims) = self.theora.picture_plane_dims();
        let (px, py) = (self.theora.picx as usize, self.theora.picy as usize);
        let y = (px, py, y_dims.width as usize, y_dims.height as usize);
        let c = (
            px / sx,
            py / sy,
            c_dims.width as usize,
            c_dims.height as usize,
        );
        let (sy_w, sc_w) = (store.dims_y.width as usize, store.dims_c.width as usize);
        crop_plane(&store.previous_y, sy_w, y, &mut out.y)?;
        crop_plane(&store.previous_cb, sc_w, c, &mut out.u)?;
        crop_plane(&store.previous_cr, sc_w, c, &mut out.v)?;
        out.width = y_dims.width as u16;
        out.height = y_dims.height as u16;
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
