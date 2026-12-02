#![forbid(unsafe_code)]
//! Presentation-only audio decoding, bus mixing, stereo panning, and backends.

pub mod backend;
#[cfg(not(target_arch = "wasm32"))]
pub mod desktop;
pub mod events;
pub mod mixer;
pub mod sound;
#[cfg(target_arch = "wasm32")]
pub mod web;

pub use backend::{AudioBackend, NullBackend, PlayedCommand};
#[cfg(not(target_arch = "wasm32"))]
pub use desktop::DesktopBackend;
pub use events::{AudioConfig, AudioPlayer, EventSound, MusicConfig, VolumeConfig};
pub use mixer::{Bus, BusVolumes, Mixer, PlayParams, pan_from_world_x, pan_gains};
pub use sound::{AudioError, SoundData, decode_bytes, decode_ogg, decode_wav, load_file};
#[cfg(target_arch = "wasm32")]
pub use web::WebBackend;

/// Attempts to open the platform's real audio playback backend.
pub fn try_open_backend() -> Result<Box<dyn AudioBackend>, AudioError> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        Ok(Box::new(DesktopBackend::try_new()?))
    }
    #[cfg(target_arch = "wasm32")]
    {
        Ok(Box::new(WebBackend::try_new()?))
    }
}

/// Opens the platform audio backend, falling back cleanly to `NullBackend::silent()` if unavailable.
pub fn open_default_backend() -> Box<dyn AudioBackend> {
    match try_open_backend() {
        Ok(backend) => backend,
        Err(err) => {
            eprintln!("audio device unavailable, using silent backend: {err}");
            Box::new(NullBackend::silent())
        }
    }
}
