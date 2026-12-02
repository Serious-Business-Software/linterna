//! JSON event-to-sound configuration and replay-compatible `AudioPlayer`.

use crate::backend::AudioBackend;
use crate::mixer::{Bus, PlayParams, pan_from_world_x};
use crate::sound::{AudioError, SoundData, decode_bytes, load_file};
use game::{Event, replay::EventRecord};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path, sync::Arc};

fn default_one() -> f32 {
    1.0
}
fn default_sfx() -> Bus {
    Bus::Sfx
}
fn check_vol(v: f32, field: &str) -> Result<(), AudioError> {
    if v.is_finite() && (0.0..=1.0).contains(&v) {
        return Ok(());
    }
    Err(AudioError::Config(format!("{field}: volume {v}")))
}
fn check_sound(sounds: &BTreeMap<String, String>, name: &str, ctx: &str) -> Result<(), AudioError> {
    if sounds.contains_key(name) {
        return Ok(());
    }
    Err(AudioError::Config(format!("{ctx}: unknown sound {name:?}")))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct VolumeConfig {
    pub master: f32,
    pub music: f32,
    pub sfx: f32,
}
impl Default for VolumeConfig {
    fn default() -> VolumeConfig {
        let (master, music, sfx) = (1.0, 1.0, 1.0);
        Self { master, music, sfx }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventSound {
    pub sound: String,
    #[serde(default = "default_sfx")]
    pub bus: Bus,
    #[serde(default = "default_one")]
    pub volume: f32,
    /// Horizontal world-unit offsets from the camera centre (listener), keyed by event id.
    #[serde(default)]
    pub pan_by_id: BTreeMap<u32, f32>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MusicConfig {
    pub sound: String,
    #[serde(default = "default_one")]
    pub volume: f32,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AudioConfig {
    pub volumes: VolumeConfig,
    pub sounds: BTreeMap<String, String>,
    pub music: Option<MusicConfig>,
    pub events: BTreeMap<String, EventSound>,
}

impl AudioConfig {
    pub fn from_json(text: &str) -> Result<AudioConfig, AudioError> {
        let cfg: Self =
            serde_json::from_str(text).map_err(|e| AudioError::Config(e.to_string()))?;
        check_vol(cfg.volumes.master, "volumes.master")?;
        check_vol(cfg.volumes.music, "volumes.music")?;
        check_vol(cfg.volumes.sfx, "volumes.sfx")?;
        if let Some(m) = &cfg.music {
            check_vol(m.volume, "music.volume")?;
            check_sound(&cfg.sounds, &m.sound, "music")?;
        }
        for (kind, ev) in &cfg.events {
            check_vol(ev.volume, kind)?;
            check_sound(&cfg.sounds, &ev.sound, kind)?;
            if ev.pan_by_id.values().any(|x| !x.is_finite()) {
                return Err(AudioError::Config(format!("{kind}: non-finite pan_by_id")));
            }
        }
        Ok(cfg)
    }
    pub fn from_file(path: &Path) -> Result<AudioConfig, AudioError> {
        Self::from_json(&std::fs::read_to_string(path)?)
    }
}

pub struct AudioPlayer<B: AudioBackend> {
    backend: B,
    config: AudioConfig,
    sounds: BTreeMap<String, Arc<SoundData>>,
}

impl<B: AudioBackend> AudioPlayer<B> {
    pub fn new(mut backend: B, config: AudioConfig) -> AudioPlayer<B> {
        backend.set_volume(Bus::Master, config.volumes.master);
        backend.set_volume(Bus::Music, config.volumes.music);
        backend.set_volume(Bus::Sfx, config.volumes.sfx);
        let sounds = BTreeMap::new();
        Self {
            backend,
            config,
            sounds,
        }
    }
    pub fn load_sound_bytes(&mut self, name: &str, bytes: &[u8]) -> Result<(), AudioError> {
        self.sounds.insert(name.into(), decode_bytes(bytes)?.into());
        Ok(())
    }
    pub fn load_sounds_from_dir(&mut self, dir: &Path) -> Result<(), AudioError> {
        for (name, rel) in &self.config.sounds {
            self.sounds
                .insert(name.clone(), load_file(&dir.join(rel))?.into());
        }
        Ok(())
    }
    pub fn start_configured_music(&mut self) {
        if let Some(m) = &self.config.music
            && let Some(data) = self.sounds.get(&m.sound)
        {
            self.backend.play_music(&m.sound, data, m.volume);
        }
    }
    pub fn stop_music(&mut self) {
        self.backend.stop_music();
    }
    fn trigger(&mut self, kind: &str, id: u32, lx: f32, hw: f32, pos_x: Option<f32>) {
        if let Some(ev) = self.config.events.get(kind)
            && let Some(data) = self.sounds.get(&ev.sound)
        {
            let pan = match pos_x {
                Some(wx) => pan_from_world_x(wx, lx, hw),
                None => ev
                    .pan_by_id
                    .get(&id)
                    .copied()
                    .map_or(0.0, |offset| pan_from_world_x(offset, 0.0, hw)),
            };
            let (bus, volume, looping) = (ev.bus, ev.volume, false);
            self.backend.play_one_shot(
                &ev.sound,
                data,
                PlayParams {
                    bus,
                    volume,
                    pan,
                    looping,
                },
            );
        }
    }
    pub fn handle_events(&mut self, events: &[Event], listener_x: f32, half_width: f32) {
        self.handle_events_with_pos(events, listener_x, half_width, |_| None);
    }
    pub fn handle_events_with_pos(
        &mut self,
        evs: &[Event],
        lx: f32,
        hw: f32,
        f: impl Fn(&Event) -> Option<f32>,
    ) {
        for ev in evs {
            self.trigger(ev.kind, ev.id, lx, hw, f(ev));
        }
    }
    pub fn handle_event_records(&mut self, events: &[EventRecord], lx: f32, hw: f32) {
        for ev in events {
            self.trigger(&ev.kind, ev.id, lx, hw, None);
        }
    }
    pub fn set_volume(&mut self, bus: Bus, volume: f32) {
        self.backend.set_volume(bus, volume);
    }
    pub fn volume(&self, bus: Bus) -> f32 {
        self.backend.volume(bus)
    }
    pub fn unlock(&mut self) {
        self.backend.unlock();
    }
    pub fn backend(&self) -> &B {
        &self.backend
    }
    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }
}
