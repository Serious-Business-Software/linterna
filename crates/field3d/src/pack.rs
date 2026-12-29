//! Chunks as short text. Each byte is guessed from the ones before it and only the error is written. Most are zero,
//! and a run of zeros is written as its length. Then come six bits a letter, in the base64url alphabet.

use crate::chunk::{Chunk, FAR, SAMPLES, SIDE, Slot};
use alloc::string::String;
use alloc::vec::Vec;

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

const AIR: u8 = 0;
const SOLID: u8 = 1;
const STORED: u8 = 2;

type Bytes = [u8; SAMPLES];

/// What a distance would be if the ground were flat here: right for most samples, a few 64ths off for the others.
fn flat(at: &Bytes, i: usize) -> u8 {
    let [x, y, z] = [i % SIDE, i / SIDE % SIDE, i / SIDE / SIDE];
    let back = |dx: usize, dy: usize, dz: usize| {
        let inside = x >= dx && y >= dy && z >= dz;
        if inside {
            at[i - dx - SIDE * (dy + SIDE * dz)]
        } else {
            0
        }
    };
    let near = back(1, 0, 0)
        .wrapping_add(back(0, 1, 0))
        .wrapping_add(back(0, 0, 1));
    let far = back(1, 1, 0)
        .wrapping_add(back(1, 0, 1))
        .wrapping_add(back(0, 1, 1));
    near.wrapping_sub(far).wrapping_add(back(1, 1, 1))
}

/// What a material would be if it were that of the sample before.
fn same(at: &Bytes, i: usize) -> u8 {
    if i == 0 { 0 } else { at[i - 1] }
}

fn write(at: &Bytes, guess: fn(&Bytes, usize) -> u8, out: &mut Vec<u8>) {
    let mut zeros = 0u8;
    for i in 0..SAMPLES {
        let error = at[i].wrapping_sub(guess(at, i));
        if zeros > 0 && (error != 0 || zeros == u8::MAX) {
            out.extend([0, zeros]);
            zeros = 0;
        }
        if error == 0 {
            zeros += 1;
        } else {
            out.push(error);
        }
    }
    if zeros > 0 {
        out.extend([0, zeros]);
    }
}

fn read(bytes: &mut impl Iterator<Item = u8>, guess: fn(&Bytes, usize) -> u8) -> Option<Bytes> {
    let (mut at, mut i) = ([0; SAMPLES], 0);
    while i < SAMPLES {
        let error = bytes.next()?;
        let run = if error == 0 {
            usize::from(bytes.next()?)
        } else {
            1
        };
        if run == 0 || i + run > SAMPLES {
            return None;
        }
        for _ in 0..run {
            at[i] = error.wrapping_add(guess(&at, i));
            i += 1;
        }
    }
    Some(at)
}

pub fn pack(slot: &Slot) -> String {
    let mut bytes = Vec::new();
    match slot {
        Slot::Air => bytes.push(AIR),
        Slot::Solid(material) => bytes.extend([SOLID, *material]),
        Slot::Stored(chunk) => {
            bytes.push(STORED);
            write(&chunk.distance.map(i8::cast_unsigned), flat, &mut bytes);
            write(&chunk.material, same, &mut bytes);
        }
    }
    let mut text = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for three in bytes.chunks(3) {
        let bits =
            three.iter().fold(0, |bits, b| bits << 8 | u32::from(*b)) << (8 * (3 - three.len()));
        for i in 0..=three.len() {
            text.push(char::from(LETTERS[(bits >> (18 - 6 * i)) as usize % 64]));
        }
    }
    text
}

/// The chunk that `text` was made from, `None` if it was made from none.
pub fn unpack(text: &str) -> Option<Slot> {
    let mut bytes = Vec::with_capacity(text.len());
    for four in text.as_bytes().chunks(4) {
        let mut bits = 0;
        for letter in four {
            bits = bits << 6 | LETTERS.iter().position(|l| l == letter)? as u32;
        }
        let read = (bits << (6 * (4 - four.len()))).to_be_bytes();
        bytes.extend(&read[1..four.len()]);
    }
    let mut bytes = bytes.into_iter();
    let slot = match bytes.next()? {
        AIR => Slot::Air,
        SOLID => Slot::Solid(bytes.next()?),
        STORED => {
            let distance = read(&mut bytes, flat)?.map(u8::cast_signed);
            let material = read(&mut bytes, same)?;
            // Air keeps no material, and there is no distance past the last.
            let kept = |(d, m): (&i8, &u8)| *d >= -FAR && (*d < FAR || *m == 0);
            if !distance.iter().zip(&material).all(kept) {
                return None;
            }
            Slot::of(Chunk::new(distance, material))
        }
        _ => return None,
    };
    bytes.next().is_none().then_some(slot)
}
