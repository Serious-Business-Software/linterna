//! Reading a PNG a row at a time, so a page of images never has to fit in memory whole.

use alloc::{boxed::Box, vec, vec::Vec};
use miniz_oxide::inflate::stream::{InflateState, inflate};
use miniz_oxide::{DataFormat, MZFlush};

/// Splits the next chunk off a PNG: its type and its bytes. The checksum is not looked at.
fn chunk<'a>(rest: &mut &'a [u8]) -> Option<(&'a [u8], &'a [u8])> {
    let (head, after) = rest.split_at_checked(8)?;
    let long = u32::from_be_bytes(head[..4].try_into().ok()?) as usize;
    let (data, after) = after.split_at_checked(long)?;
    *rest = after.get(4..)?;
    Some((&head[4..], data))
}

/// A PNG of 8 bits a channel that is not interlaced, unpacked from the top a row at a time, whenever there is time.
pub(crate) struct Rows<'a> {
    pub size: [u32; 2],
    /// The bytes a pixel takes: grey, grey and alpha, red, green and blue, or all four.
    pub bytes: usize,
    /// The number of the next row.
    pub next: u32,
    /// What follows the part that is being unpacked, and the rest of that part.
    rest: &'a [u8],
    data: &'a [u8],
    state: Box<InflateState>,
    /// Each with the number of its filter in front.
    line: Vec<u8>,
    above: Vec<u8>,
}

impl<'a> Rows<'a> {
    /// `None` for any other picture.
    pub fn open(file: &'a [u8]) -> Option<Rows<'a>> {
        let mut rest = file.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
        let (kind, head) = chunk(&mut rest)?;
        if kind != b"IHDR" || head.len() != 13 {
            return None;
        }
        let side = |at: usize| Some(u32::from_be_bytes(head[at..at + 4].try_into().ok()?));
        let (w, h) = (side(0)?, side(4)?);
        let bytes = match (head[8], head[9], head[12]) {
            (8, 0, 0) => 1,
            (8, 4, 0) => 2,
            (8, 2, 0) => 3,
            (8, 6, 0) => 4,
            _ => return None,
        };
        if w == 0 || h == 0 || w > 1 << 14 {
            return None;
        }
        let long = 1 + w as usize * bytes;
        Some(Rows {
            size: [w, h],
            bytes,
            next: 0,
            rest,
            data: &[],
            state: InflateState::new_boxed(DataFormat::Zlib),
            line: vec![0; long],
            above: vec![0; long],
        })
    }

    pub fn is_done(&self) -> bool {
        self.next == self.size[1]
    }

    /// The next row, or `None` when the file is broken there.
    pub fn row(&mut self) -> Option<&[u8]> {
        let mut filled = 0;
        while filled < self.line.len() {
            let room = &mut self.line[filled..];
            let done = inflate(&mut self.state, self.data, room, MZFlush::None);
            self.data = &self.data[done.bytes_consumed..];
            filled += done.bytes_written;
            if done.bytes_consumed == 0 && done.bytes_written == 0 {
                self.data = loop {
                    if let (b"IDAT", data) = chunk(&mut self.rest)? {
                        break data;
                    }
                };
            }
        }
        unfilter(&mut self.line, &self.above, self.bytes)?;
        core::mem::swap(&mut self.line, &mut self.above);
        self.next += 1;
        Some(&self.above[1..])
    }
}

/// Undoes a row's filter, whose number is its first byte, given the row above it.
fn unfilter(line: &mut [u8], above: &[u8], bytes: usize) -> Option<()> {
    let filter = line[0];
    if filter > 4 {
        return None;
    }
    for i in 1..line.len() {
        let before = |row: &[u8]| if i > bytes { row[i - bytes] } else { 0 };
        let (left, up, corner) = (before(line), above[i], before(above));
        let guess = match filter {
            0 => 0,
            1 => left,
            2 => up,
            3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
            _ => {
                let [a, b, c] = [left, up, corner].map(i16::from);
                let far = |v: i16| (a + b - c - v).abs();
                match (far(a), far(b), far(c)) {
                    (pa, pb, pc) if pa <= pb && pa <= pc => left,
                    (_, pb, pc) if pb <= pc => up,
                    _ => corner,
                }
            }
        };
        line[i] = line[i].wrapping_add(guess);
    }
    Some(())
}
