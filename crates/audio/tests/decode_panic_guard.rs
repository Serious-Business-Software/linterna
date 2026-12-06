//! Verifies WAV and OGG decoding catch decoder panics and convert them into `AudioError::Decode`.

use audio::sound::catch_decode_panic;
use audio::{AudioError, SoundData, decode_ogg, decode_wav};

#[test]
fn catch_decode_panic_converts_panic_into_decode_error() {
    let err = catch_decode_panic("OGG", || -> Result<SoundData, AudioError> {
        panic!("simulated decoder panic");
    })
    .unwrap_err();
    match err {
        AudioError::Decode(msg) => {
            assert!(msg.contains("OGG"), "{msg}");
            assert!(msg.contains("panicked"), "{msg}");
        }
        other => panic!("expected AudioError::Decode, got {other:?}"),
    }

    let ok = catch_decode_panic("WAV", || SoundData::from_mono(22_050, vec![0.0; 4])).unwrap();
    assert_eq!(ok.frames(), 4);
}

#[test]
fn malformed_wav_and_ogg_inputs_return_decode_errors_without_panicking() {
    let bad_wavs: &[&[u8]] = &[
        b"",
        b"RIFF",
        b"RIFF\xff\xff\xff\xffWAVEfmt \x10\x00\x00\x00\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00data\x04\x00\x00\x00\x00\x00\x00\x00",
        b"RIFF\x24\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x03\x00\x01\x00\x44\xac\x00\x00\x10\xb1\x02\x00\x04\x00\x20\x00data\x00\x00\x00\x00",
    ];
    for bytes in bad_wavs {
        let err = decode_wav(bytes).unwrap_err();
        assert!(matches!(err, AudioError::Decode(_)), "{err:?}");
    }

    let bad_oggs: &[&[u8]] = &[
        b"",
        b"OggS",
        b"OggS\x00\x02\x00\x00\x00\x00\x00\x00\x00\x00\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x01\x1e\x01vorbis\x00\x00\x00\x00\x00\x00\x00\x00\x00",
    ];
    for bytes in bad_oggs {
        let err = decode_ogg(bytes).unwrap_err();
        assert!(matches!(err, AudioError::Decode(_)), "{err:?}");
    }
}
