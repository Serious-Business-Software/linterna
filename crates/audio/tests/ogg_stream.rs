//! Ogg Vorbis sounds decode to exactly their source length, and a `StreamDecoder` plays them a packet at a time:
//! the same samples as a full decode, a seamless loop, and a buffer that never grows past one packet.

use audio::{MAX_BUFFERED_SAMPLES, StreamedSound, decode_ogg, ogg_length};
use std::num::{NonZeroU8, NonZeroU32};
use std::sync::Arc;

/// A tone with a slow sweep, `frames` long, on `channels` channels (each a little higher than the last).
fn tone(rate: u32, channels: usize, frames: usize) -> Vec<Vec<f32>> {
    (0..channels)
        .map(|c| {
            (0..frames)
                .map(|i| {
                    let t = i as f32 / rate as f32;
                    let f = 220.0 * (c + 1) as f32 + 60.0 * t;
                    0.5 * (std::f32::consts::TAU * f * t).sin()
                })
                .collect()
        })
        .collect()
}

fn encode(rate: u32, planar: &[Vec<f32>]) -> Vec<u8> {
    let mut enc = vorbis_enc::EncoderBuilder::new(
        NonZeroU32::new(rate).unwrap(),
        NonZeroU8::new(planar.len() as u8).unwrap(),
        Vec::new(),
    )
    .bitrate_management_strategy(vorbis_enc::BitrateManagementStrategy::QualityVbr {
        target_quality: 0.5,
    })
    .stream_serial(7)
    .build()
    .unwrap();
    enc.encode_audio_block(planar).unwrap();
    enc.finish().unwrap()
}

#[test]
fn a_short_sound_decodes_to_its_exact_length() {
    for (rate, channels, frames) in [(22_050, 1, 3_000), (44_100, 2, 1_234), (48_000, 1, 70_001)] {
        let src = tone(rate, channels, frames);
        let ogg = encode(rate, &src);
        assert_eq!(ogg_length(&ogg), Some(frames as u64));
        let pcm = decode_ogg(&ogg).unwrap();
        assert_eq!(pcm.frames(), frames, "{rate} Hz, {channels} channel(s)");
        assert_eq!(pcm.channels, channels as u16);
        assert_eq!(pcm.sample_rate, rate);
        let sound = StreamedSound::from_ogg(ogg).unwrap();
        assert_eq!(sound.frames(), frames as u64);
        assert_eq!(sound.channels(), channels as u16);
    }
}

#[test]
fn the_decoded_sound_is_close_to_its_source() {
    let src = tone(22_050, 1, 22_050);
    let pcm = decode_ogg(&encode(22_050, &src)).unwrap();
    let err: f32 = src[0]
        .iter()
        .zip(pcm.samples.iter())
        .map(|(a, b)| (a - b) * (a - b))
        .sum();
    let sig: f32 = src[0].iter().map(|a| a * a).sum();
    let snr_db = 10.0 * (sig / err).log10();
    assert!(snr_db > 20.0, "SNR {snr_db} dB");
}

#[test]
fn streaming_gives_the_same_samples_as_a_full_decode() {
    let ogg = encode(44_100, &tone(44_100, 2, 50_000));
    let full = decode_ogg(&ogg).unwrap();
    let sound = Arc::new(StreamedSound::from_ogg(ogg).unwrap());
    let mut dec = sound.decoder(false).unwrap();
    let mut got = Vec::new();
    let mut chunk = [0.0f32; 734];
    loop {
        let n = dec.read(&mut chunk);
        got.extend_from_slice(&chunk[..n]);
        assert!(dec.buffered() <= MAX_BUFFERED_SAMPLES);
        if n < chunk.len() {
            break;
        }
    }
    assert_eq!(got.len(), full.samples.len());
    assert_eq!(&got[..], &full.samples[..]);
    assert_eq!(
        dec.read(&mut chunk),
        0,
        "a sound that does not loop stays ended"
    );
}

#[test]
fn a_looping_stream_starts_over_without_a_gap() {
    let ogg = encode(22_050, &tone(22_050, 1, 5_000));
    let full = decode_ogg(&ogg).unwrap();
    let sound = Arc::new(StreamedSound::from_ogg(ogg).unwrap());
    let mut dec = sound.decoder(true).unwrap();
    let mut got = vec![0.0f32; 5_000 * 3 + 1_700];
    assert_eq!(dec.read(&mut got), got.len());
    for (i, s) in got.iter().enumerate() {
        assert_eq!(*s, full.samples[i % 5_000], "sample {i}");
    }
    assert!(dec.is_looping());
}

#[test]
fn a_long_stream_keeps_its_buffer_bounded() {
    let ogg = encode(48_000, &tone(48_000, 2, 48_000 * 4));
    let sound = Arc::new(StreamedSound::from_ogg(ogg).unwrap());
    assert!(sound.compressed_len() < 48_000 * 4 * 2 * 4 / 10);
    assert!((sound.seconds() - 4.0).abs() < 1e-9);
    let mut dec = sound.decoder(true).unwrap();
    let mut max = 0;
    for _ in 0..48_000 * 12 {
        assert!(dec.next_frame().is_some());
        max = max.max(dec.buffered());
    }
    assert!(max > 0 && max <= MAX_BUFFERED_SAMPLES, "buffered {max}");
}

#[test]
fn corrupt_streams_are_refused() {
    assert!(StreamedSound::from_ogg(&b"OggS"[..]).is_err());
    assert!(StreamedSound::from_ogg(&b"RIFF0000WAVE"[..]).is_err());
    let mut ogg = encode(22_050, &tone(22_050, 1, 2_000));
    let n = ogg.len();
    ogg.truncate(n / 2);
    if let Ok(sound) = StreamedSound::from_ogg(ogg) {
        let mut dec = Arc::new(sound).decoder(true).unwrap();
        let mut out = vec![0.0f32; 10_000];
        dec.read(&mut out);
        assert!(out.iter().all(|s| s.is_finite()));
    }
}
