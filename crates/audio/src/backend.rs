//! Audio playback backend trait and headless `NullBackend`.

use crate::mixer::{Bus, BusVolumes, PlayParams};
use crate::sound::SoundData;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub struct PlayedCommand {
    pub sound: String,
    pub bus: Bus,
    pub volume: f32,
    pub pan: f32,
    pub looping: bool,
}

/// Returns whether a Web Audio one-shot should play for the given context running state.
/// One-shots are dropped while the `AudioContext` is suspended (or closed) so they do not pile up.
pub fn web_allows_one_shot(is_running: bool) -> bool {
    is_running
}

pub trait AudioBackend {
    fn play_one_shot(&mut self, name: &str, sound: &Arc<SoundData>, params: PlayParams);
    fn play_music(&mut self, name: &str, sound: &Arc<SoundData>, volume: f32);
    fn stop_music(&mut self);
    fn set_volume(&mut self, bus: Bus, volume: f32);
    fn volume(&self, bus: Bus) -> f32;
    fn unlock(&mut self) {}
}

impl AudioBackend for Box<dyn AudioBackend> {
    fn play_one_shot(&mut self, name: &str, sound: &Arc<SoundData>, params: PlayParams) {
        (**self).play_one_shot(name, sound, params);
    }
    fn play_music(&mut self, name: &str, sound: &Arc<SoundData>, volume: f32) {
        (**self).play_music(name, sound, volume);
    }
    fn stop_music(&mut self) {
        (**self).stop_music();
    }
    fn set_volume(&mut self, bus: Bus, volume: f32) {
        (**self).set_volume(bus, volume);
    }
    fn volume(&self, bus: Bus) -> f32 {
        (**self).volume(bus)
    }
    fn unlock(&mut self) {
        (**self).unlock();
    }
}

#[derive(Debug, Default)]
pub struct NullBackend {
    record: bool,
    recorded: Vec<PlayedCommand>,
    volumes: BusVolumes,
    music: Option<String>,
}

impl NullBackend {
    pub fn silent() -> NullBackend {
        Self::default()
    }
    pub fn recording() -> NullBackend {
        Self {
            record: true,
            ..Self::default()
        }
    }
    pub fn recorded(&self) -> &[PlayedCommand] {
        &self.recorded
    }
    pub fn clear_recorded(&mut self) {
        self.recorded.clear();
    }
    pub fn music_playing(&self) -> Option<&str> {
        self.music.as_deref()
    }
    fn push(&mut self, name: &str, bus: Bus, volume: f32, pan: f32, looping: bool) {
        let sound = name.to_string();
        self.recorded.push(PlayedCommand {
            sound,
            bus,
            volume,
            pan,
            looping,
        });
    }
}

impl AudioBackend for NullBackend {
    fn play_one_shot(&mut self, name: &str, _sound: &Arc<SoundData>, p: PlayParams) {
        if self.record {
            self.push(name, p.bus, p.volume, p.pan, p.looping);
        }
    }
    fn play_music(&mut self, name: &str, _sound: &Arc<SoundData>, volume: f32) {
        if self.record {
            self.music = Some(name.to_string());
            self.push(name, Bus::Music, volume, 0.0, true);
        }
    }
    fn stop_music(&mut self) {
        self.music = None;
    }
    fn set_volume(&mut self, bus: Bus, volume: f32) {
        self.volumes.set(bus, volume);
    }
    fn volume(&self, bus: Bus) -> f32 {
        self.volumes.get(bus)
    }
}
