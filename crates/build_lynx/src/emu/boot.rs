//! Pure-Rust Atari Lynx cartridge boot-frame RSA signing and clean-room Mikey boot verification.
//!
//! Each boot frame begins with 1 count byte (`256 - num_blocks`), followed by `num_blocks`
//! 51-byte blocks (stored reversed on cartridge). Each decrypted 51-byte big-endian block holds
//! the sentinel `0x15` at byte 0 and 50 delta-encoded plaintext bytes at indices `50..=1`.

use super::rsa_keys::{KEY_BYTES, PRIVATE_EXPONENT, PUBLIC_EXPONENT, PUBLIC_MODULUS};
use std::cmp::Ordering;

const BUF_LEN: usize = KEY_BYTES + 1;
const CHUNK_BYTES: usize = KEY_BYTES - 1;
const SENTINEL: u8 = 0x15;

fn from_be51(src: &[u8; KEY_BYTES]) -> [u8; BUF_LEN] {
    let mut out = [0u8; BUF_LEN];
    out[1..].copy_from_slice(src);
    out
}

fn sub_in_place(a: &mut [u8; BUF_LEN], b: &[u8; BUF_LEN]) {
    let mut borrow = 0i16;
    for i in (0..BUF_LEN).rev() {
        let diff = i16::from(a[i]) - i16::from(b[i]) - borrow;
        if diff < 0 {
            a[i] = (diff + 256) as u8;
            borrow = 1;
        } else {
            a[i] = diff as u8;
            borrow = 0;
        }
    }
}

fn add_mod(a: &mut [u8; BUF_LEN], b: &[u8; BUF_LEN], m: &[u8; BUF_LEN]) {
    let mut carry = 0u16;
    for i in (0..BUF_LEN).rev() {
        let sum = u16::from(a[i]) + u16::from(b[i]) + carry;
        a[i] = sum as u8;
        carry = sum >> 8;
    }
    if (*a).cmp(m) != Ordering::Less {
        sub_in_place(a, m);
    }
}

fn mod_mul(a: &[u8; BUF_LEN], b: &[u8; BUF_LEN], m: &[u8; BUF_LEN]) -> [u8; BUF_LEN] {
    let mut acc = [0u8; BUF_LEN];
    let mut base = *a;
    while base.cmp(m) != Ordering::Less {
        sub_in_place(&mut base, m);
    }
    for byte in b.iter().rev() {
        for bit in 0..8 {
            if (byte & (1 << bit)) != 0 {
                add_mod(&mut acc, &base, m);
            }
            let doubled = base;
            add_mod(&mut base, &doubled, m);
        }
    }
    acc
}

fn mod_pow(base: &[u8; KEY_BYTES], exp: &[u8]) -> [u8; KEY_BYTES] {
    let modulus = from_be51(&PUBLIC_MODULUS);
    let mut acc = [0u8; BUF_LEN];
    acc[BUF_LEN - 1] = 1;
    let mut cur = from_be51(base);
    for &byte in exp.iter().rev() {
        for bit in 0..8 {
            if (byte & (1 << bit)) != 0 {
                acc = mod_mul(&acc, &cur, &modulus);
            }
            cur = mod_mul(&cur, &cur, &modulus);
        }
    }
    let mut out = [0u8; KEY_BYTES];
    out.copy_from_slice(&acc[1..]);
    out
}

/// Signs `plaintext` (1..=250 bytes, padded with zeroes to a 50-byte multiple) into an Atari Lynx
/// RSA-encrypted boot frame (`[256 - blocks, reversed_block_0, ...]`).
pub fn sign_boot_frame(plaintext: &[u8]) -> Result<Vec<u8>, &'static str> {
    if plaintext.is_empty() || plaintext.len() > CHUNK_BYTES * 5 {
        return Err("boot payload must be 1..=250 bytes");
    }
    let blocks = plaintext.len().div_ceil(CHUNK_BYTES);
    let mut out = Vec::with_capacity(1 + blocks * KEY_BYTES);
    out.push((256 - blocks) as u8);
    let mut acc = 0u8;
    for chunk_idx in 0..blocks {
        let mut block = [0u8; KEY_BYTES];
        block[0] = SENTINEL;
        for j in 0..CHUNK_BYTES {
            let p = plaintext
                .get(chunk_idx * CHUNK_BYTES + j)
                .copied()
                .unwrap_or(0);
            let delta = p.wrapping_sub(acc);
            acc = p;
            block[KEY_BYTES - 1 - j] = delta;
        }
        let mut enc = mod_pow(&block, &PRIVATE_EXPONENT);
        enc.reverse();
        out.extend_from_slice(&enc);
    }
    Ok(out)
}

/// Verifies and decrypts an Atari Lynx RSA boot frame using the public modulus `N` and `e = 3`.
/// Rejects malformed frames or blocks whose decrypted sentinel byte does not match `0x15`.
pub fn verify_boot_frame(frame: &[u8]) -> Result<Vec<u8>, &'static str> {
    let Some(&count_byte) = frame.first() else {
        return Err("empty boot frame");
    };
    let blocks = usize::from(0u8.wrapping_sub(count_byte));
    if blocks == 0 || blocks > 5 || frame.len() < 1 + blocks * KEY_BYTES {
        return Err("invalid boot frame length or block count");
    }
    let mut plaintext = Vec::with_capacity(blocks * CHUNK_BYTES);
    let mut acc = 0u8;
    for b in 0..blocks {
        let start = 1 + b * KEY_BYTES;
        let mut enc = [0u8; KEY_BYTES];
        enc.copy_from_slice(&frame[start..start + KEY_BYTES]);
        enc.reverse();
        let dec = mod_pow(&enc, &[PUBLIC_EXPONENT]);
        if dec[0] != SENTINEL {
            return Err("boot block RSA verification failed");
        }
        for i in (1..KEY_BYTES).rev() {
            acc = acc.wrapping_add(dec[i]);
            plaintext.push(acc);
        }
    }
    Ok(plaintext)
}
