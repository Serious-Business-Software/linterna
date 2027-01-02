#![forbid(unsafe_code)]
//! Presentation-only audio decoding, bus mixing, stereo panning, and backends.
//!
//! For positional audio, emit a sound event with `game::TickCtx::emit_at(kind, id, value, position)`
//! and add `"falloff": {"inner": 4, "outer": 16}` to the event mapping in the audio JSON.
//! Radii are nonnegative whole world units with `inner <= outer`. The configured volume is
//! multiplied by a linear gain over the 2D distance from the camera centre when the event plays.
//! Gain is full through the inner radius. At or beyond the outer radius, no voice starts.
//! Equal radii make the outer radius a hard cutoff.
//! Pan follows the horizontal offset and reaches full left or right at the camera's half width.
//! When falloff or the position is absent, the configured volume and `pan_by_id` still apply.
//!
//! The desktop and web players pass `Session::event_positions()` alongside the tick's events.
//! Replay files store positions by tick and event index in the optional `event_positions` map.
//! Use `AudioPlayer::handle_event_records_at` with that tick's positions (or an empty map)
//! and the playback camera centre to hear positional sounds from a recording.

pub mod backend;
pub mod captions;
#[cfg(not(target_arch = "wasm32"))]
pub mod desktop;
pub mod effects;
pub mod events;
pub mod mixer;
pub mod score;
pub mod session;
pub mod sound;
mod spatial;
pub mod spatial3d;
pub mod stream;
#[cfg(target_arch = "wasm32")]
pub mod web;

pub use backend::{
    AudioBackend, AudioCommand, DirectedCmd, NullBackend, PlayedCommand, RenderBackend,
    web_allows_one_shot, web_migration_frame,
};
#[cfg(not(target_arch = "wasm32"))]
pub use desktop::DesktopBackend;
pub use effects::{Effect, MAX_BUS_EFFECTS};
pub use events::{
    AudioConfig, AudioPlayer, EventSound, MusicConfig, MusicEvent, ScoreMode, StopEvent,
    StreamConfig, VolumeConfig,
};
pub use mixer::{
    Bus, BusVolumes, MAX_STREAMS, MAX_VOICES, Mixer, PlayParams, pan_from_world_x, pan_gains,
    render_planar, stereo_balance_gains,
};
pub use session::{RouteChange, SessionAction, SessionEvent, SessionPolicy};
pub use sound::{AudioError, SoundData, decode_bytes, decode_ogg, decode_wav, load_file};
pub use spatial::Falloff;
pub use spatial3d::spatial_gain_and_pan_3d;
pub use stream::{
    MAX_BUFFERED_SAMPLES, MAX_DIRECTED_FRAMES, PcmSource, StreamDecoder, StreamedSound, ogg_length,
};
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
