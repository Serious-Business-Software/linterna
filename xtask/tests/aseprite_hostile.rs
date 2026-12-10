//! Truncated and corrupted Aseprite files are errors or files, never panics (lane Q-2).

use xtask::aseprite::{MAX_SIDE, parse};

fn fixture(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/tests/data/aseprite/{name}.aseprite.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    let hex: Vec<u8> = std::fs::read(path)
        .unwrap()
        .into_iter()
        .filter(u8::is_ascii_hexdigit)
        .collect();
    hex.chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

/// Every result must stay within the caps whatever the input.
fn check(bytes: &[u8]) {
    if let Ok(ase) = parse(bytes) {
        assert!(ase.width <= MAX_SIDE && ase.height <= MAX_SIDE);
        assert_eq!(ase.palette.len(), 256);
    }
}

#[test]
fn every_truncation_is_an_error_even_when_the_header_agrees() {
    for name in ["rgba", "indexed", "gray"] {
        let good = fixture(name);
        assert!(parse(&good).is_ok());
        for len in 0..good.len() {
            assert!(parse(&good[..len]).is_err(), "{name} cut to {len}");
            if len >= 4 {
                let mut cut = good[..len].to_vec();
                cut[..4].copy_from_slice(&(len as u32).to_le_bytes());
                assert!(
                    parse(&cut).is_err(),
                    "{name} cut to {len} with its size patched"
                );
            }
        }
    }
}

#[test]
fn every_corrupted_byte_parses_or_fails_without_panicking() {
    for name in ["rgba", "indexed", "gray"] {
        let good = fixture(name);
        for at in 0..good.len() {
            for value in [
                0x00,
                0x01,
                0x7F,
                0x80,
                0xFF,
                good[at] ^ 0xFF,
                good[at] ^ 0x01,
            ] {
                let mut bad = good.clone();
                bad[at] = value;
                check(&bad);
            }
        }
    }
}

#[test]
fn a_seeded_scramble_of_many_bytes_never_panics() {
    let good = fixture("rgba");
    let mut seed: u32 = 0x1234_5678;
    for _ in 0..2000 {
        let mut bad = good.clone();
        for _ in 0..8 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let at = (seed >> 8) as usize % bad.len();
            bad[at] = (seed >> 24) as u8;
        }
        check(&bad);
    }
}
