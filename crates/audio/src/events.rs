//! JSON event-to-sound configuration and replay-compatible `AudioPlayer`.

use crate::backend::AudioBackend;
use crate::mixer::{Bus, PlayParams, pan_from_world_x};
use crate::sound::{AudioError, SoundData, decode_bytes, load_file};
use crate::spatial::Falloff;
use game::{Event, EventPosition, EventPositions, Fx, WorldPos, replay::EventRecord};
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
    /// Opts into distance and pan based on the event's world position.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub falloff: Option<Falloff>,
}

impl EventSound {
    fn legacy_pan(&self, id: u32, half_width: f32) -> f32 {
        self.pan_by_id
            .get(&id)
            .copied()
            .map_or(0.0, |offset| pan_from_world_x(offset, 0.0, half_width))
    }

    fn spatial_gain_pan(
        &self,
        id: u32,
        position: Option<&EventPosition>,
        listener: WorldPos,
        half_width: f32,
    ) -> Option<(f32, f32)> {
        let (Some(falloff), Some(position)) = (self.falloff, position) else {
            return Some((1.0, self.legacy_pan(id, half_width)));
        };
        let offset = position.offset_from(listener);
        let gain = falloff.gain(offset)?;
        // Convert to the mixer's units after calculating the world offset and gain.
        let raw_one = Fx::ONE.raw() as f32;
        let pan = pan_from_world_x(offset[0] as f32 / raw_one, 0.0, half_width);
        Some((gain.raw() as f32 / raw_one, pan))
    }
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
            if ev
                .falloff
                .is_some_and(|falloff| falloff.inner > falloff.outer)
            {
                return Err(AudioError::Config(format!(
                    "{kind}: falloff.inner must be at most falloff.outer"
                )));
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
    fn trigger(&mut self, kind: &str, gain_pan: impl FnOnce(&EventSound) -> Option<(f32, f32)>) {
        if let Some(ev) = self.config.events.get(kind)
            && let Some(data) = self.sounds.get(&ev.sound)
            && let Some((gain, pan)) = gain_pan(ev)
        {
            self.backend.play_one_shot(
                &ev.sound,
                data,
                PlayParams {
                    bus: ev.bus,
                    volume: ev.volume * gain,
                    pan,
                    looping: false,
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
            let pos_x = f(ev);
            self.trigger(ev.kind, |sound| {
                let pan = match pos_x {
                    Some(x) => pan_from_world_x(x, lx, hw),
                    None => sound.legacy_pan(ev.id, hw),
                };
                Some((1.0, pan))
            });
        }
    }
    pub fn handle_event_records(&mut self, events: &[EventRecord], _lx: f32, hw: f32) {
        for ev in events {
            self.trigger(&ev.kind, |sound| Some((1.0, sound.legacy_pan(ev.id, hw))));
        }
    }

    /// Plays live events with the positions emitted alongside them and the current camera centre.
    pub fn handle_events_at(
        &mut self,
        events: &[Event],
        positions: &EventPositions,
        listener: WorldPos,
        half_width: f32,
    ) {
        for (i, ev) in events.iter().enumerate() {
            self.trigger(ev.kind, |sound| {
                sound.spatial_gain_pan(ev.id, positions.get(&i), listener, half_width)
            });
        }
    }

    /// Plays one replay tick using its recorded positions and the listener at playback.
    pub fn handle_event_records_at(
        &mut self,
        events: &[EventRecord],
        positions: &EventPositions,
        listener: WorldPos,
        half_width: f32,
    ) {
        for (i, ev) in events.iter().enumerate() {
            self.trigger(&ev.kind, |sound| {
                sound.spatial_gain_pan(ev.id, positions.get(&i), listener, half_width)
            });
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
