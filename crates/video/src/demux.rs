//! The Ogg page and packet layout the video crate reads: a page's header facts and its packet pieces.
use crate::error::VideoError;

/// Header type flags: the first packet continues from the previous page, and the page opens a stream.
pub(crate) const CONTINUED: u8 = 0x01;
pub(crate) const FIRST: u8 = 0x02;

/// A piece of one Ogg packet inside one page; a packet longer than a page arrives in pieces the caller joins.
pub(crate) enum Piece<'a> {
    Whole(&'a [u8]),
    Start(&'a [u8]),
    Middle(&'a [u8]),
    End(&'a [u8]),
}

/// One parsed Ogg page header for the page a cursor holds; the piece cursor walks the lacing table and the
/// body by index, so no packet is copied.
#[derive(Clone, Copy)]
pub(crate) struct PageState {
    pub(crate) serial: u32,
    /// The page's granule position, or `None` when it is -1 (no packet ends on the page).
    pub(crate) granule: Option<u64>,
    pub(crate) flags: u8,
    segments: usize,
    seg: usize,
    at: usize,
}

impl PageState {
    /// Parses the capture pattern, structure version and lacing table of `page`.
    pub(crate) fn parse(page: &[u8]) -> Result<PageState, VideoError> {
        if page.len() < 27 || &page[..4] != b"OggS" || page[4] != 0 {
            return Err(VideoError::Corrupt("not an Ogg page".into()));
        }
        let segments = usize::from(page[26]);
        if page.len() < 27 + segments {
            return Err(VideoError::Corrupt("short Ogg lacing table".into()));
        }
        let mut granule = [0u8; 8];
        granule.copy_from_slice(&page[6..14]);
        let mut serial = [0u8; 4];
        serial.copy_from_slice(&page[14..18]);
        Ok(PageState {
            serial: u32::from_le_bytes(serial),
            granule: u64::try_from(i64::from_le_bytes(granule)).ok(),
            flags: page[5],
            segments,
            seg: 0,
            at: 27 + segments,
        })
    }

    /// Whether this page opens a logical stream.
    pub(crate) fn is_first(&self) -> bool {
        self.flags & FIRST != 0
    }

    /// Moves the piece cursor to the start of the last packet in `page`, the only packet a keyframe page
    /// contributes to a seek.
    pub(crate) fn seek_last_packet(&mut self, page: &[u8]) {
        let (mut seg, mut at) = (0usize, 27 + self.segments);
        let (mut start_seg, mut start_at) = (seg, at);
        while seg < self.segments {
            let Some(&raw) = page.get(27 + seg) else {
                break;
            };
            seg += 1;
            at += usize::from(raw);
            if raw < 255 && seg < self.segments {
                start_seg = seg;
                start_at = at;
            }
        }
        if start_seg < self.segments {
            self.seg = start_seg;
            self.at = start_at;
        }
    }

    /// The next packet piece of `page` in page order, or `None` when the page holds no more pieces.
    pub(crate) fn next_piece<'a>(&mut self, page: &'a [u8]) -> Option<Piece<'a>> {
        if self.seg >= self.segments {
            return None;
        }
        let from_previous = self.seg == 0 && self.flags & CONTINUED != 0;
        let start = self.at;
        while self.seg < self.segments {
            let raw = *page.get(27 + self.seg)?;
            self.seg += 1;
            self.at = (self.at + usize::from(raw)).min(page.len());
            if raw < 255 {
                let bytes = &page[start..self.at];
                return Some(match from_previous {
                    true => Piece::End(bytes),
                    false => Piece::Whole(bytes),
                });
            }
        }
        let bytes = &page[start..self.at];
        Some(match from_previous {
            true => Piece::Middle(bytes),
            false => Piece::Start(bytes),
        })
    }
}
