//! WAV and OGG Vorbis decoding tests.

use audio::{AudioError, decode_bytes, decode_ogg};
use std::io::Cursor;

fn decode_hex(text: &str) -> Vec<u8> {
    let hex: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    assert_eq!(hex.len() % 2, 0);
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn decodes_16bit_pcm_and_float_wav() {
    let mut pcm_buf = Vec::new();
    {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::new(Cursor::new(&mut pcm_buf), spec).unwrap();
        for sample in [0i16, 16_384, -16_384, 32_767] {
            writer.write_sample(sample).unwrap();
        }
        writer.finalize().unwrap();
    }
    let pcm = decode_bytes(&pcm_buf).unwrap();
    assert_eq!(pcm.sample_rate, 44_100);
    assert_eq!(pcm.channels, 1);
    assert_eq!(pcm.frames(), 4);
    assert!((pcm.samples[0] - 0.0).abs() < 1e-3);
    assert!((pcm.samples[1] - 0.5).abs() < 1e-3);
    assert!((pcm.samples[2] + 0.5).abs() < 1e-3);
    assert!((pcm.samples[3] - 1.0).abs() < 1e-3);

    let mut flt_buf = Vec::new();
    {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 48_000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut writer = hound::WavWriter::new(Cursor::new(&mut flt_buf), spec).unwrap();
        for sample in [0.25f32, -0.75, -0.5, 0.5, 0.0, 1.0] {
            writer.write_sample(sample).unwrap();
        }
        writer.finalize().unwrap();
    }
    let flt = decode_bytes(&flt_buf).unwrap();
    assert_eq!(flt.sample_rate, 48_000);
    assert_eq!(flt.channels, 2);
    assert_eq!(flt.frames(), 3);
    for (got, exp) in flt
        .samples
        .iter()
        .zip([0.25f32, -0.75, -0.5, 0.5, 0.0, 1.0])
    {
        assert!((got - exp).abs() < 1e-3, "got {got}, expected {exp}");
    }
}

#[test]
fn decodes_ogg_vorbis() {
    let raw = decode_hex(include_str!("data/beep_ogg.txt"));
    let via_auto = decode_bytes(&raw).unwrap();
    let via_ogg = decode_ogg(&raw).unwrap();

    assert!(via_auto.sample_rate > 0);
    assert!(via_auto.channels >= 1);
    assert!(via_auto.frames() > 0);
    assert!(via_auto.samples.iter().all(|s| s.is_finite()));
    assert_eq!(via_auto.sample_rate, via_ogg.sample_rate);
    assert_eq!(via_auto.channels, via_ogg.channels);
    assert_eq!(via_auto.frames(), via_ogg.frames());
}

#[test]
fn rejects_corrupt_or_unknown_audio_bytes() {
    for bad in [&b""[..], b"NOTAUDIO", b"RIFF", b"OggS"] {
        let err = decode_bytes(bad).unwrap_err();
        assert!(matches!(err, AudioError::Decode(_)), "{err:?}");
    }
}
