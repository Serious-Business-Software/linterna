//! Decoded PCM sound buffers and WAV/OGG Vorbis loaders.

use std::{fmt::Display, io::Cursor, path::Path, sync::Arc};

#[derive(thiserror::Error, Debug)]
pub enum AudioError {
    #[error("audio io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("audio decode error: {0}")]
    Decode(String),
    #[error("unknown sound {0:?}")]
    UnknownSound(String),
    #[error("invalid audio config: {0}")]
    Config(String),
    #[error("audio device error: {0}")]
    Device(String),
}

#[derive(Clone, Debug)]
pub struct SoundData {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Arc<[f32]>,
}

pub(crate) fn clamp_finite(v: f32, lo: f32, hi: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { 0.0 }
}
fn sanitize(s: f32) -> f32 {
    clamp_finite(s, -1.0, 1.0)
}
fn dec_err(e: impl Display) -> AudioError {
    AudioError::Decode(e.to_string())
}

impl SoundData {
    pub fn frames(&self) -> usize {
        self.samples.len() / usize::from(self.channels).max(1) * usize::from(self.channels > 0)
    }
    pub fn from_mono(sample_rate: u32, samples: Vec<f32>) -> Result<SoundData, AudioError> {
        if sample_rate == 0 {
            return Err(AudioError::Decode("sample rate must be non-zero".into()));
        }
        let samples: Arc<[f32]> = samples.into_iter().map(sanitize).collect();
        Ok(Self {
            sample_rate,
            channels: 1,
            samples,
        })
    }
}

fn finalize_pcm(rate: u32, ch: u16, samples: Vec<f32>) -> Result<SoundData, AudioError> {
    if rate == 0 || ch == 0 || samples.is_empty() {
        return Err(AudioError::Decode("empty or zero-rate audio stream".into()));
    }
    let (channels, samples) = if ch <= 2 {
        (ch, samples)
    } else {
        let n = usize::from(ch);
        let div = [n.div_ceil(2) as f32, (n / 2).max(1) as f32];
        let stereo = samples.chunks_exact(n).flat_map(|f| {
            let lr = f.chunks(2).fold([0.0f32; 2], |a, c| {
                [a[0] + c[0], a[1] + c.get(1).copied().unwrap_or(0.0)]
            });
            [sanitize(lr[0] / div[0]), sanitize(lr[1] / div[1])]
        });
        (2, stereo.collect())
    };
    Ok(SoundData {
        sample_rate: rate,
        channels,
        samples: Arc::from(samples),
    })
}

/// Runs a decoder closure inside `std::panic::catch_unwind`, converting any panic into `AudioError::Decode`.
pub fn catch_decode_panic<F>(format: &str, f: F) -> Result<SoundData, AudioError>
where
    F: FnOnce() -> Result<SoundData, AudioError> + std::panic::UnwindSafe,
{
    match std::panic::catch_unwind(f) {
        Ok(res) => res,
        Err(_) => Err(AudioError::Decode(format!("{format} decoder panicked"))),
    }
}

fn decode_wav_inner(bytes: &[u8]) -> Result<SoundData, AudioError> {
    let r = hound::WavReader::new(Cursor::new(bytes)).map_err(dec_err)?;
    let spec = r.spec();
    let samples: Result<Vec<f32>, _> = match spec.sample_format {
        hound::SampleFormat::Float => r.into_samples::<f32>().map(|x| x.map(sanitize)).collect(),
        hound::SampleFormat::Int => {
            if !(1..=32).contains(&spec.bits_per_sample) {
                return Err(AudioError::Decode(format!(
                    "bad WAV bits: {}",
                    spec.bits_per_sample
                )));
            }
            let div = (1u64 << (spec.bits_per_sample - 1)) as f32;
            r.into_samples::<i32>()
                .map(|x| x.map(|s| sanitize(s as f32 / div)))
                .collect()
        }
    };
    finalize_pcm(spec.sample_rate, spec.channels, samples.map_err(dec_err)?)
}

pub fn decode_wav(bytes: &[u8]) -> Result<SoundData, AudioError> {
    catch_decode_panic("WAV", || decode_wav_inner(bytes))
}

fn decode_ogg_inner(bytes: &[u8]) -> Result<SoundData, AudioError> {
    let mut r = lewton::inside_ogg::OggStreamReader::new(Cursor::new(bytes)).map_err(dec_err)?;
    let mut samples = Vec::new();
    while let Some(pkt) = r.read_dec_packet_itl().map_err(dec_err)? {
        samples.extend(pkt.into_iter().map(|s| sanitize(f32::from(s) / 32768.0)));
    }
    finalize_pcm(
        r.ident_hdr.audio_sample_rate,
        u16::from(r.ident_hdr.audio_channels),
        samples,
    )
}

pub fn decode_ogg(bytes: &[u8]) -> Result<SoundData, AudioError> {
    catch_decode_panic("OGG", || decode_ogg_inner(bytes))
}

pub fn decode_bytes(bytes: &[u8]) -> Result<SoundData, AudioError> {
    match bytes.get(..4) {
        Some(b"RIFF") => decode_wav(bytes),
        Some(b"OggS") => decode_ogg(bytes),
        _ => Err(AudioError::Decode("unsupported audio header".into())),
    }
}

pub fn load_file(path: &Path) -> Result<SoundData, AudioError> {
    decode_bytes(&std::fs::read(path)?)
}
