#![forbid(unsafe_code)]
//! Presentation-only audio decoding, bus mixing, stereo panning, and backends.

pub mod backend;
pub mod events;
pub mod mixer;
pub mod sound;

pub use backend::{AudioBackend, NullBackend, PlayedCommand};
pub use events::{AudioConfig, AudioPlayer, EventSound, MusicConfig, VolumeConfig};
pub use mixer::{Bus, BusVolumes, Mixer, PlayParams, pan_from_world_x, pan_gains};
pub use sound::{AudioError, SoundData, decode_bytes, decode_ogg, decode_wav, load_file};
