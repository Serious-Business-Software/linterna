//! Reading a PNG a row at a time, so a page of images never has to fit in memory whole.

use alloc::{vec, vec::Vec};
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

/// Calls `row` with the number and the bytes of each row of a PNG of 8 bits a channel that is not interlaced, from the
/// top: with grey, grey and alpha, red, green and blue, or all four, by the bytes a pixel takes. Returns the size, or
/// `None` for any other picture and for a broken one, whose first rows may have been given.
pub(crate) fn rows(file: &[u8], mut row: impl FnMut(u32, &[u8], usize)) -> Option<[u32; 2]> {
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
    // Each row has the number of its filter in front.
    let long = 1 + w as usize * bytes;
    let (mut line, mut above): (Vec<u8>, Vec<u8>) = (vec![0; long], vec![0; long]);
    let (mut filled, mut y) = (0, 0);
    let mut state = InflateState::new_boxed(DataFormat::Zlib);
    loop {
        let (kind, mut data) = chunk(&mut rest)?;
        if kind != b"IDAT" {
            continue;
        }
        loop {
            let done = inflate(&mut state, data, &mut line[filled..], MZFlush::None);
            data = &data[done.bytes_consumed..];
            filled += done.bytes_written;
            if filled < long {
                if done.bytes_consumed == 0 && done.bytes_written == 0 {
                    break;
                }
                continue;
            }
            unfilter(&mut line, &above, bytes)?;
            row(y, &line[1..], bytes);
            core::mem::swap(&mut line, &mut above);
            (filled, y) = (0, y + 1);
            if y == h {
                return Some([w, h]);
            }
        }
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
