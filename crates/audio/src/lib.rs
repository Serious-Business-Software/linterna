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

pub use backend::{AudioBackend, NullBackend, PlayedCommand, web_allows_one_shot};
#[cfg(not(target_arch = "wasm32"))]
pub use desktop::DesktopBackend;
pub use events::{AudioConfig, AudioPlayer, EventSound, MusicConfig, VolumeConfig};
pub use mixer::{
    Bus, BusVolumes, MAX_VOICES, Mixer, PlayParams, pan_from_world_x, pan_gains,
    stereo_balance_gains,
};
pub use sound::{AudioError, SoundData, decode_bytes, decode_ogg, decode_wav, load_file};
#[cfg(target_arch = "wasm32")]
pub use web::WebBackend;

/// Returns true when a `LINTERNA_NO_DEVICES` environment value disables opening hardware devices.
pub fn devices_disabled_value(value: Option<&str>) -> bool {
    value.is_some_and(|v| !v.is_empty() && v != "0")
}

/// Returns true when `LINTERNA_NO_DEVICES` is set to a non-empty value other than `"0"`.
pub fn devices_disabled() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let raw = std::env::var_os("LINTERNA_NO_DEVICES");
        let text = raw.as_deref().map(std::ffi::OsStr::to_string_lossy);
        devices_disabled_value(text.as_deref())
    }
    #[cfg(target_arch = "wasm32")]
    {
        devices_disabled_value(None)
    }
}

/// Resolves an attempted backend open, falling back to `NullBackend::silent()` on error.
pub fn backend_or_silent(
    opened: Result<Box<dyn AudioBackend>, AudioError>,
) -> Box<dyn AudioBackend> {
    match opened {
        Ok(backend) => backend,
        Err(err) => {
            eprintln!("audio device unavailable, using silent backend: {err}");
            Box::new(NullBackend::silent())
        }
    }
}

/// Attempts to open the platform's real audio playback backend.
pub fn try_open_backend() -> Result<Box<dyn AudioBackend>, AudioError> {
    if devices_disabled() {
        return Err(AudioError::Device(
            "audio devices disabled by LINTERNA_NO_DEVICES".into(),
        ));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Ok(Box::new(DesktopBackend::try_new()?))
    }
    #[cfg(target_arch = "wasm32")]
    {
        Ok(Box::new(WebBackend::try_new()?))
    }
}

/// Opens the platform audio backend, falling back cleanly to `NullBackend::silent()` if unavailable
/// or disabled via `LINTERNA_NO_DEVICES=1`.
pub fn open_default_backend() -> Box<dyn AudioBackend> {
    if devices_disabled() {
        return Box::new(NullBackend::silent());
    }
    backend_or_silent(try_open_backend())
}
