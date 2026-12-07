//! `cargo xtask audio`: encodes each game's WAV sources (`crates/<game>/audio/source/<name>.wav`) to Ogg Vorbis
//! (`crates/<game>/audio/<name>.ogg`) with `vorbis-enc`, a pure-Rust port of the aoTuV encoder, and records what
//! each file was made from in `crates/<game>/audio/encoded.json`, so `--check` can tell a stale file without an
//! encoder's float rounding mattering.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::num::{NonZeroU8, NonZeroU32};
use std::path::{Path, PathBuf};

/// Vorbis quality, from -0.2 to 1.0. 0.4 is about 64 kbit/s for stereo at 44.1 kHz and transparent for game
/// effects and music.
pub const QUALITY: f32 = 0.4;
/// The Ogg stream serial every file gets, so the same source and encoder give the same bytes.
const SERIAL: i32 = 0x4c69_6e74;

/// `audio/encoded.json`: the quality used and, for each sound, hashes of its source and of the file made from it.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Encoded {
    pub quality: f32,
    pub files: BTreeMap<String, Hashes>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hashes {
    pub source: String,
    pub ogg: String,
}

/// A 64-bit FNV-1a hash as 16 hex digits.
pub fn fnv(bytes: &[u8]) -> String {
    let h = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{h:016x}")
}

/// Encodes a WAV file (8 to 32 bit integer or float, any channel count) to Ogg Vorbis at `quality`.
pub fn encode_wav(wav: &[u8], quality: f32) -> Result<Vec<u8>> {
    let r = hound::WavReader::new(std::io::Cursor::new(wav))?;
    let spec = r.spec();
    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => r.into_samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let scale = (1u64 << (spec.bits_per_sample.clamp(1, 32) - 1)) as f32;
            let s = r.into_samples::<i32>().collect::<Result<Vec<_>, _>>()?;
            s.into_iter().map(|x| x as f32 / scale).collect()
        }
    };
    let ch = usize::from(spec.channels);
    let (Some(rate), Some(channels)) = (
        NonZeroU32::new(spec.sample_rate),
        NonZeroU8::new(u8::try_from(ch)?),
    ) else {
        bail!("a WAV needs a sample rate and at least one channel");
    };
    let planar: Vec<Vec<f32>> = (0..ch)
        .map(|c| interleaved.iter().skip(c).step_by(ch).copied().collect())
        .collect();
    if planar[0].is_empty() {
        bail!("the WAV has no samples");
    }
    let strategy = vorbis_enc::BitrateManagementStrategy::QualityVbr {
        target_quality: quality,
    };
    let mut enc = vorbis_enc::EncoderBuilder::new(rate, channels, Vec::new())
        .bitrate_management_strategy(strategy)
        .stream_serial(SERIAL)
        .build()?;
    enc.encode_audio_block(&planar)?;
    Ok(enc.finish()?)
}

/// The WAV sources of the game at `dir`, by sound name.
pub fn sources(dir: &Path) -> Result<BTreeMap<String, PathBuf>> {
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(dir.join("audio/source"))? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "wav")
            && let Some(name) = path.file_stem().and_then(|s| s.to_str())
        {
            out.insert(name.to_string(), path);
        }
    }
    Ok(out)
}

fn record_path(dir: &Path) -> PathBuf {
    dir.join("audio/encoded.json")
}

fn ogg_path(dir: &Path, name: &str) -> PathBuf {
    dir.join("audio").join(format!("{name}.ogg"))
}

fn read_record(dir: &Path) -> Encoded {
    let text = std::fs::read_to_string(record_path(dir)).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

/// Encodes every source of the game at `dir`, removes files made from sources that are gone and writes the
/// record. Returns the files written.
pub fn encode_game(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut record = Encoded {
        quality: QUALITY,
        files: BTreeMap::new(),
    };
    let mut written = Vec::new();
    for (name, src) in sources(dir)? {
        let wav = std::fs::read(&src)?;
        let ogg = encode_wav(&wav, QUALITY).with_context(|| src.display().to_string())?;
        let path = ogg_path(dir, &name);
        std::fs::write(&path, &ogg)?;
        let (source, ogg) = (fnv(&wav), fnv(&ogg));
        record.files.insert(name, Hashes { source, ogg });
        written.push(path);
    }
    for name in read_record(dir).files.keys() {
        if !record.files.contains_key(name) {
            let _ = std::fs::remove_file(ogg_path(dir, name));
        }
    }
    let text = serde_json::to_string_pretty(&record)? + "\n";
    std::fs::write(record_path(dir), text)?;
    written.push(record_path(dir));
    Ok(written)
}

/// The files of the game at `dir` that do not match their sources: an Ogg file missing, changed by hand or made
/// from an older source or quality, and a record entry or file whose source is gone.
pub fn check_game(dir: &Path) -> Result<Vec<String>> {
    let record = read_record(dir);
    let sources = sources(dir)?;
    let mut stale = Vec::new();
    for (name, src) in &sources {
        let path = ogg_path(dir, name);
        let fresh = record.files.get(name).is_some_and(|h| {
            record.quality == QUALITY
                && std::fs::read(src).is_ok_and(|b| fnv(&b) == h.source)
                && std::fs::read(&path).is_ok_and(|b| fnv(&b) == h.ogg)
        });
        if !fresh {
            stale.push(path.display().to_string());
        }
    }
    for name in record.files.keys().filter(|n| !sources.contains_key(*n)) {
        stale.push(ogg_path(dir, name).display().to_string());
    }
    Ok(stale)
}

/// Every `crates/<name>` directory under `root` with an `audio/source` directory, sorted.
pub fn games(root: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(root.join("crates"))? {
        let dir = entry?.path();
        if dir.join("audio/source").is_dir() {
            out.push(dir);
        }
    }
    out.sort();
    Ok(out)
}

/// `cargo xtask audio [--check]`: encodes every game's sources, or with `check` only reports stale files.
pub fn run(root: &Path, check: bool) -> Result<bool> {
    let mut ok = true;
    for dir in games(root)? {
        if check {
            for path in check_game(&dir)? {
                println!("stale: {path} (run `cargo xtask audio`)");
                ok = false;
            }
        } else {
            let written = encode_game(&dir)?;
            let bytes: u64 = written
                .iter()
                .filter(|p| p.extension().is_some_and(|e| e == "ogg"))
                .filter_map(|p| std::fs::metadata(p).ok())
                .map(|m| m.len())
                .sum();
            let n = written.len() - 1;
            println!(
                "{}: {n} sound(s), {bytes} bytes of Ogg Vorbis",
                dir.display()
            );
        }
    }
    Ok(ok)
}
