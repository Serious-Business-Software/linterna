use crate::bytes::ClipBytes;
use crate::caps::{MAX_OGG_PAGE_BYTES, READ_BUFFER};
use crate::error::VideoError;

/// The `READ_BUFFER` window under a cursor: a cache of the bytes last read from the source, never a
/// whole-file load. A failed or `Pending` read leaves the window as it was.
struct Window<B: ClipBytes> {
    bytes: B,
    len: u64,
    buf: Vec<u8>,
    buf_start: u64,
    buf_len: usize,
}

impl<B: ClipBytes> Window<B> {
    /// Makes the window hold bytes starting at `offset` and returns how many are available from there.
    fn fill(&mut self, offset: u64) -> Result<usize, VideoError> {
        if offset >= self.buf_start && offset < self.buf_start + self.buf_len as u64 {
            return Ok(self.buf_len - (offset - self.buf_start) as usize);
        }
        if offset >= self.len {
            self.buf_start = offset;
            self.buf_len = 0;
            return Ok(0);
        }
        let want = (self.len - offset).min(READ_BUFFER as u64) as usize;
        let n = self.bytes.read_at(offset, &mut self.buf[..want])?;
        self.buf_start = offset;
        self.buf_len = n;
        Ok(n)
    }

    /// Fills `dst` from `offset` through the window, or fails with `Corrupt` at the end of the clip.
    fn read_into(&mut self, offset: u64, dst: &mut [u8]) -> Result<(), VideoError> {
        let mut done = 0;
        while done < dst.len() {
            let at = offset + done as u64;
            let avail = self.fill(at)?;
            if avail == 0 {
                return Err(VideoError::Corrupt(format!(
                    "clip ended at byte {at} of {}",
                    self.len
                )));
            }
            let start = (at - self.buf_start) as usize;
            let n = (dst.len() - done).min(avail);
            dst[done..done + n].copy_from_slice(&self.buf[start..start + n]);
            done += n;
        }
        Ok(())
    }
}

/// Buffered cursor over any `ClipBytes`: small reads and Ogg page reads go through a `READ_BUFFER`
/// window, and a page is assembled in a `MAX_OGG_PAGE_BYTES` page buffer before the cursor moves, so a
/// `Pending` read leaves the position and the pending page unchanged and the read can be retried later.
pub struct BytesCursor<B: ClipBytes> {
    src: Window<B>,
    pos: u64,
    page: Vec<u8>,
    page_len: usize,
    page_at: u64,
    pages: u64,
}

impl<B: ClipBytes> BytesCursor<B> {
    /// Wraps `bytes`, positioned at byte 0.
    pub fn new(bytes: B) -> BytesCursor<B> {
        let len = bytes.len();
        BytesCursor {
            src: Window {
                bytes,
                len,
                buf: vec![0u8; READ_BUFFER],
                buf_start: 0,
                buf_len: 0,
            },
            pos: 0,
            page: vec![0u8; MAX_OGG_PAGE_BYTES],
            page_len: 0,
            page_at: 0,
            pages: 0,
        }
    }

    /// Length of the clip in bytes.
    pub fn len(&self) -> u64 {
        self.src.len
    }

    /// Whether the clip is empty.
    pub fn is_empty(&self) -> bool {
        self.src.len == 0
    }

    /// Current byte position.
    pub fn position(&self) -> u64 {
        self.pos
    }

    /// The page most recently read by [`BytesCursor::next_page`], whole: its 27-byte header, lacing table and
    /// body. Empty before the first page.
    pub fn page(&self) -> &[u8] {
        &self.page[..self.page_len]
    }

    /// The byte offset in the clip where the page most recently read starts.
    pub fn page_at(&self) -> u64 {
        self.page_at
    }

    /// How many Ogg pages [`BytesCursor::next_page`] has read from this cursor.
    pub fn pages_read(&self) -> u64 {
        self.pages
    }

    /// Moves to `offset`, clamped to the clip length.
    pub fn seek(&mut self, offset: u64) -> Result<(), VideoError> {
        self.pos = offset.min(self.src.len);
        Ok(())
    }

    /// Fills `out` from the current position; `Corrupt` when the clip ends first.
    pub fn read_exact(&mut self, out: &mut [u8]) -> Result<(), VideoError> {
        let mut done = 0;
        while done < out.len() {
            let n = self.read_some(&mut out[done..])?;
            if n == 0 {
                return Err(VideoError::Corrupt(format!(
                    "clip ended at byte {} of {}",
                    self.pos, self.src.len
                )));
            }
            done += n;
        }
        Ok(())
    }

    /// Reads up to `out.len()` bytes from the current position, short at the end of the clip (0 there).
    pub fn read_some(&mut self, out: &mut [u8]) -> Result<usize, VideoError> {
        if out.is_empty() || self.pos >= self.src.len {
            return Ok(0);
        }
        let avail = self.src.fill(self.pos)?;
        if avail == 0 {
            return Ok(0);
        }
        let start = (self.pos - self.src.buf_start) as usize;
        let n = out.len().min(avail);
        out[..n].copy_from_slice(&self.src.buf[start..start + n]);
        self.pos += n as u64;
        Ok(n)
    }

    /// Reads the next Ogg page into the page buffer: `Ok(None)` at the end of the clip, `Corrupt` when no
    /// page starts at the position, and `Pending` with the position unchanged when the bytes are not
    /// fetched yet.
    pub fn next_page(&mut self) -> Result<Option<&[u8]>, VideoError> {
        self.page_len = 0;
        if self.pos >= self.src.len {
            return Ok(None);
        }
        let mut header = [0u8; 27];
        self.src.read_into(self.pos, &mut header)?;
        if &header[..4] != b"OggS" {
            return Err(VideoError::Corrupt(format!(
                "no Ogg page at byte {}",
                self.pos
            )));
        }
        let segments = usize::from(header[26]);
        let mut lacing = [0u8; 255];
        self.src.read_into(self.pos + 27, &mut lacing[..segments])?;
        let body: usize = lacing[..segments].iter().map(|&l| usize::from(l)).sum();
        let total = 27 + segments + body;
        self.page[..27].copy_from_slice(&header);
        self.page[27..27 + segments].copy_from_slice(&lacing[..segments]);
        self.src.read_into(
            self.pos + 27 + segments as u64,
            &mut self.page[27 + segments..total],
        )?;
        self.page_at = self.pos;
        self.page_len = total;
        self.pages += 1;
        self.pos += total as u64;
        Ok(Some(&self.page[..total]))
    }
}
