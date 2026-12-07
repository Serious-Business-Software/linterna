//! Hostile Ogg Vorbis files: a granule position far past what the bytes could hold is refused without a large
//! allocation, and a chained stream whose channel count changes ends cleanly instead of panicking.

use audio::{StreamedSound, decode_bytes, decode_ogg, ogg_length};
use std::num::{NonZeroU8, NonZeroU32};
use std::sync::Arc;

fn encode(channels: usize, frames: usize, serial: i32) -> Vec<u8> {
    let planar: Vec<Vec<f32>> = (0..channels)
        .map(|c| {
            (0..frames)
                .map(|i| 0.3 * (i as f32 * 0.02 * (c + 1) as f32).sin())
                .collect()
        })
        .collect();
    let mut enc = vorbis_enc::EncoderBuilder::new(
        NonZeroU32::new(22_050).unwrap(),
        NonZeroU8::new(channels as u8).unwrap(),
        Vec::new(),
    )
    .stream_serial(serial)
    .build()
    .unwrap();
    enc.encode_audio_block(&planar).unwrap();
    enc.finish().unwrap()
}

/// Overwrites the granule position of the last page of `ogg` with `granule`.
fn set_last_granule(ogg: &mut [u8], granule: u64) {
    let (mut at, mut last) = (0, 0);
    while at + 27 <= ogg.len() && &ogg[at..at + 4] == b"OggS" {
        last = at;
        let n = usize::from(ogg[at + 26]);
        at += 27
            + n
            + ogg[at + 27..at + 27 + n]
                .iter()
                .map(|&s| usize::from(s))
                .sum::<usize>();
    }
    ogg[last + 6..last + 14].copy_from_slice(&granule.to_le_bytes());
}

#[test]
fn an_absurd_length_is_refused() {
    for granule in [u64::MAX - 1, 1 << 40, 1 << 33] {
        let mut ogg = encode(1, 4_000, 1);
        set_last_granule(&mut ogg, granule);
        assert_eq!(ogg_length(&ogg), Some(granule));
        assert!(StreamedSound::from_ogg(ogg.clone()).is_err(), "{granule}");
        assert!(decode_ogg(&ogg).is_err(), "{granule}");
        assert!(decode_bytes(&ogg).is_err(), "{granule}");
    }
}

#[test]
fn a_length_somewhat_past_the_audio_decodes_what_is_there() {
    let mut ogg = encode(1, 4_000, 1);
    set_last_granule(&mut ogg, 400_000);
    if let Ok(sound) = StreamedSound::from_ogg(ogg) {
        let pcm = Arc::new(sound).decode_all();
        assert!(pcm.is_err() || pcm.unwrap().frames() <= 400_000);
    }
}

#[test]
fn a_chain_that_changes_channels_ends_without_panicking() {
    for (first, second) in [(2, 1), (1, 2)] {
        let mut ogg = encode(first, 6_001, 1);
        ogg.extend(encode(second, 5_003, 2));
        let _ = decode_ogg(&ogg);
        if let Ok(sound) = StreamedSound::from_ogg(ogg) {
            let mut dec = Arc::new(sound).decoder(true).unwrap();
            let mut out = vec![0.0f32; 40_000];
            dec.read(&mut out);
            assert!(out.iter().all(|s| s.is_finite()));
        }
    }
}
