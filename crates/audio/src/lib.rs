#![forbid(unsafe_code)]
//! Presentation-only audio decoding, bus mixing, stereo panning, and backends.

pub mod mixer;
pub mod sound;

pub use mixer::{Bus, BusVolumes, Mixer, PlayParams, pan_from_world_x, pan_gains};
pub use sound::{AudioError, SoundData, decode_bytes, decode_ogg, decode_wav, load_file};
