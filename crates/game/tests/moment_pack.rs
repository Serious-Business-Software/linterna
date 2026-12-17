//! The `run` value of a moment link (ML-2a): DEFLATE then strict unpadded base64url, inflating to at most
//! `MAX_RUN_BYTES`, with every bad input an error and never a panic.

use game::moment::{MAX_RUN_BYTES, MomentError, pack, unpack};

fn rng(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

#[test]
fn packed_bytes_round_trip_in_the_url_alphabet() {
    let mut seed = 0x1234_5678;
    for len in [0usize, 1, 2, 3, 4, 5, 63, 64, 65, 1000, 70_000] {
        let bytes: Vec<u8> = (0..len).map(|_| rng(&mut seed) as u8).collect();
        let text = pack(&bytes);
        assert!(
            text.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
            "{len}"
        );
        assert_eq!(unpack(&text).unwrap(), bytes, "{len}");
    }
}

#[test]
fn repetitive_text_packs_small() {
    let text = pack(
        "{\"players\":[{\"axis\":[0,0],\"buttons\":0}]}"
            .repeat(500)
            .as_bytes(),
    );
    assert!(text.len() < 400, "{} chars", text.len());
}

#[test]
fn non_canonical_or_foreign_base64_is_refused() {
    let good = pack(b"hello");
    for bad in [
        format!("{good}="),
        good.replace('-', "+"),
        "A".into(),
        "AAA+".into(),
        "AAA/".into(),
        "AB".into(), // the last character has unused bits set
        "AAB".into(),
        " AAAA".into(),
    ] {
        if bad == good {
            continue;
        }
        assert!(unpack(&bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_deflate_bomb_stops_at_the_limit() {
    let bomb = pack(&vec![b'a'; MAX_RUN_BYTES + 1]);
    assert!(bomb.len() < 8000, "{} chars", bomb.len());
    assert!(matches!(unpack(&bomb), Err(MomentError::TooLarge { .. })));
    assert_eq!(
        unpack(&pack(&vec![b'a'; MAX_RUN_BYTES])).unwrap().len(),
        MAX_RUN_BYTES
    );
}

#[test]
fn truncated_corrupt_and_random_text_never_panics() {
    let mut seed = 77;
    let bytes: Vec<u8> = (0..5000).map(|_| rng(&mut seed) as u8 % 4).collect();
    let good = pack(&bytes);
    for cut in [1, 2, good.len() / 2, good.len() - 1] {
        let _ = unpack(&good[..cut]);
    }
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    for _ in 0..20_000 {
        let len = (rng(&mut seed) % 64) as usize;
        let text: String = (0..len)
            .map(|_| alphabet[(rng(&mut seed) % 64) as usize] as char)
            .collect();
        let _ = unpack(&text);
    }
}
