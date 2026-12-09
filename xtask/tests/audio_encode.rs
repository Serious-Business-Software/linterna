//! `cargo xtask audio` turns a game's WAV sources into Ogg Vorbis files and a record of what they were made from,
//! and a check finds them stale when a source, a file or the quality changes. The last test holds every committed
//! game to its sources.

use std::path::{Path, PathBuf};
use xtask::audio::{QUALITY, check_game, encode_game, encode_wav, fnv, games};

fn wav(frames: usize, channels: u16, pitch: f32) -> Vec<u8> {
    let spec = hound::WavSpec {
        channels,
        sample_rate: 22_050,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = std::io::Cursor::new(Vec::new());
    let mut w = hound::WavWriter::new(&mut cursor, spec).unwrap();
    for i in 0..frames * usize::from(channels) {
        w.write_sample((12_000.0 * (i as f32 * pitch).sin()) as i16)
            .unwrap();
    }
    w.finalize().unwrap();
    cursor.into_inner()
}

fn temp_game(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xtask-audio-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("audio/source")).unwrap();
    std::fs::write(dir.join("audio/source/blip.wav"), wav(4_000, 1, 0.05)).unwrap();
    std::fs::write(dir.join("audio/source/tune.wav"), wav(30_000, 2, 0.02)).unwrap();
    std::fs::write(dir.join("audio/source/notes.txt"), "not a sound").unwrap();
    dir
}

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap()
}

#[test]
fn every_source_becomes_a_smaller_ogg_file_and_a_record() {
    let dir = temp_game("encode");
    let written = encode_game(&dir).unwrap();
    assert_eq!(written.len(), 3);
    // The Vorbis headers are about 3.5 kB, so only the longer sound is a quarter of its source or less.
    for (name, ratio) in [("blip", 1), ("tune", 4)] {
        let ogg = read(&dir.join(format!("audio/{name}.ogg")));
        let src = read(&dir.join(format!("audio/source/{name}.wav")));
        assert_eq!(&ogg[..4], b"OggS");
        assert!(
            ogg.len() * ratio < src.len(),
            "{name}: {} of {}",
            ogg.len(),
            src.len()
        );
    }
    assert!(!dir.join("audio/notes.ogg").exists());
    let record: serde_json::Value =
        serde_json::from_slice(&read(&dir.join("audio/encoded.json"))).unwrap();
    assert_eq!(record["quality"].as_f64().unwrap() as f32, QUALITY);
    let blip = &record["files"]["blip"];
    assert_eq!(
        blip["source"],
        fnv(&read(&dir.join("audio/source/blip.wav")))
    );
    assert_eq!(blip["ogg"], fnv(&read(&dir.join("audio/blip.ogg"))));
    assert!(check_game(&dir).unwrap().is_empty());
}

#[test]
fn encoding_is_repeatable() {
    let src = wav(10_000, 2, 0.03);
    assert_eq!(
        encode_wav(&src, QUALITY).unwrap(),
        encode_wav(&src, QUALITY).unwrap()
    );
    assert_ne!(
        encode_wav(&src, QUALITY).unwrap(),
        encode_wav(&src, 0.9).unwrap()
    );
    assert!(encode_wav(b"RIFF", QUALITY).is_err());
    assert!(encode_wav(&wav(0, 1, 0.1), QUALITY).is_err());
}

#[test]
fn the_check_finds_changed_sources_files_and_leftovers() {
    let dir = temp_game("check");
    encode_game(&dir).unwrap();
    std::fs::write(dir.join("audio/source/blip.wav"), wav(4_000, 1, 0.07)).unwrap();
    let stale = check_game(&dir).unwrap();
    assert_eq!(stale.len(), 1);
    assert!(stale[0].ends_with("blip.ogg"), "{stale:?}");

    encode_game(&dir).unwrap();
    std::fs::write(dir.join("audio/tune.ogg"), b"OggS edited by hand").unwrap();
    assert!(check_game(&dir).unwrap()[0].ends_with("tune.ogg"));

    encode_game(&dir).unwrap();
    std::fs::remove_file(dir.join("audio/tune.ogg")).unwrap();
    assert_eq!(check_game(&dir).unwrap().len(), 1);

    encode_game(&dir).unwrap();
    std::fs::remove_file(dir.join("audio/source/tune.wav")).unwrap();
    assert!(check_game(&dir).unwrap()[0].ends_with("tune.ogg"));
    encode_game(&dir).unwrap();
    assert!(
        !dir.join("audio/tune.ogg").exists(),
        "a file whose source is gone is removed"
    );
    assert!(check_game(&dir).unwrap().is_empty());
}

#[test]
fn every_committed_game_matches_its_audio_sources() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    for dir in games(root).unwrap() {
        let stale = check_game(&dir).unwrap();
        assert!(
            stale.is_empty(),
            "stale (run `cargo xtask audio`): {stale:?}"
        );
    }
}
