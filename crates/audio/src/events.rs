//! JSON event-to-sound configuration and replay-compatible `AudioPlayer`.

use crate::backend::{AudioBackend, DirectedCmd};
use crate::effects::Effect;
use crate::mixer::{Bus, PlayParams, pan_from_world_x};
use crate::sound::{AudioError, SoundData, decode_bytes};
use crate::spatial::Falloff;
use crate::stream::{PcmSource, StreamedSound};
use fixed::{QuatFx, WorldPos3};
use game::a11y::Politeness;
use game::{
    Event, EventPosition, EventPosition3d, EventPositions, EventPositions3d, Fx, WorldPos,
    replay::EventRecord,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Arc,
};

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
    /// Loops the sound until it is stopped (by an event in `stop_on`, a stop event naming the sound, or the event
    /// again, which starts the loop over rather than stacking a second one).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub looping: bool,
    /// Events that stop every playing instance of this sound, as a stop event naming it would.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub stop_on: BTreeSet<String>,
    /// A short caption shown for the sound when captions are on, such as `"footsteps"` (see [`crate::captions`]).
    /// Plain text, not localized.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    /// Optional localization key for the sound's caption; takes precedence over `caption` in `Captions::hear_with`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_key: Option<String>,
    /// Optional screen-reader announcement politeness; requires `caption` or `caption_key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub announce: Option<Politeness>,
}

impl EventSound {
    fn legacy_pan(&self, id: u32, half_width: f32) -> f32 {
        self.pan_by_id
            .get(&id)
            .copied()
            .map_or(0.0, |offset| pan_from_world_x(offset, 0.0, half_width))
    }

    /// Where the event `id` at `position` sounds, from -1 (left) to 1 (right), or `None` when it is out of its
    /// falloff's reach and so plays nothing; the same pan the player uses.
    pub fn pan_for(
        &self,
        id: u32,
        position: Option<&EventPosition>,
        listener: WorldPos,
        half_width: f32,
    ) -> Option<f32> {
        self.spatial_gain_pan(id, position, listener, half_width)
            .map(|(_, pan)| pan)
    }

    /// Returns `(gain, pan)` for event `id` at `position`, or `None` when out of falloff range.
    pub fn spatial_gain_pan(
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

    #[allow(clippy::too_many_arguments)]
    pub fn pan_for_3d(
        &self,
        id: u32,
        p2: Option<&EventPosition>,
        p3: Option<&EventPosition3d>,
        l2: WorldPos,
        hw: f32,
        l3: Option<(WorldPos3, QuatFx)>,
    ) -> Option<f32> {
        self.spatial_gain_pan_3d(id, p2, p3, l2, hw, l3)
            .map(|(_, p)| p)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spatial_gain_pan_3d(
        &self,
        id: u32,
        p2: Option<&EventPosition>,
        p3: Option<&EventPosition3d>,
        l2: WorldPos,
        hw: f32,
        l3: Option<(WorldPos3, QuatFx)>,
    ) -> Option<(f32, f32)> {
        if let Some(pos) = p3 {
            let Some(falloff) = self.falloff else {
                return Some((1.0, self.legacy_pan(id, hw)));
            };
            let (lp, lr) = l3.unwrap_or((WorldPos3::ORIGIN, QuatFx::IDENTITY));
            return crate::spatial3d::spatial_gain_and_pan_3d(lp, lr, pos.0, falloff);
        }
        self.spatial_gain_pan(id, p2, l2, hw)
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MusicConfig {
    pub sound: String,
    #[serde(default = "default_one")]
    pub volume: f32,
}
/// An event that switches the music: `sound` becomes the looping music, crossfading from what played before over
/// `fade` seconds (at once for 0).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MusicEvent {
    pub sound: String,
    #[serde(default = "default_one")]
    pub volume: f32,
    #[serde(default)]
    pub fade: f32,
}

/// An event that stops sound: every playing instance of `sound` (the music too when it is that track, and nothing
/// else), or everything on `bus` (the music with it on the music and master buses), faded out over `fade` seconds
/// (at once for 0). Name one of `sound` and `bus`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StopEvent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus: Option<Bus>,
    #[serde(default)]
    pub fade: f32,
}

/// Which Ogg Vorbis sounds play from their compressed bytes, decoded as they play, instead of decoded at load:
/// those named in `sounds` and any longer than `longer_than` seconds. WAV sounds are always decoded at load.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StreamConfig {
    pub sounds: BTreeSet<String>,
    pub longer_than: f32,
}
impl Default for StreamConfig {
    fn default() -> StreamConfig {
        let (sounds, longer_than) = (BTreeSet::new(), 10.0);
        Self {
            sounds,
            longer_than,
        }
    }
}
impl StreamConfig {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
    /// Whether the sound called `name`, `seconds` long, streams.
    pub fn streams(&self, name: &str, seconds: f64) -> bool {
        self.sounds.contains(name) || seconds > f64::from(self.longer_than)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AudioConfig {
    pub volumes: VolumeConfig,
    pub sounds: BTreeMap<String, String>,
    pub music: Option<MusicConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score: Option<crate::score::Score>,
    pub events: BTreeMap<String, EventSound>,
    /// Events that switch the music track, so a game changes it from `tick` like any other sound.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub music_events: BTreeMap<String, MusicEvent>,
    /// Events that stop a sound or fade out a bus. They run before the event's own sound, if it has one.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub stop_events: BTreeMap<String, StopEvent>,
    #[serde(skip_serializing_if = "StreamConfig::is_default")]
    pub stream: StreamConfig,
}

fn check_fade(v: f32, field: &str) -> Result<(), AudioError> {
    if v.is_finite() && v >= 0.0 {
        return Ok(());
    }
    Err(AudioError::Config(format!("{field}: fade {v}")))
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
        let longer_than = cfg.stream.longer_than;
        if !(longer_than.is_finite() && longer_than >= 0.0) {
            return Err(AudioError::Config(format!(
                "stream.longer_than: {longer_than}"
            )));
        }
        for name in &cfg.stream.sounds {
            check_sound(&cfg.sounds, name, "stream")?;
        }
        for (kind, ev) in &cfg.events {
            check_vol(ev.volume, kind)?;
            check_sound(&cfg.sounds, &ev.sound, kind)?;
            if ev.pan_by_id.values().any(|x| !x.is_finite()) {
                return Err(AudioError::Config(format!("{kind}: non-finite pan_by_id")));
            }
            if ev.caption.as_ref().is_some_and(|c| c.trim().is_empty()) {
                return Err(AudioError::Config(format!("{kind}: an empty caption")));
            }
            if ev.caption_key.as_ref().is_some_and(|k| k.trim().is_empty()) {
                return Err(AudioError::Config(format!("{kind}: an empty caption_key")));
            }
            if ev.announce.is_some() && ev.caption.is_none() && ev.caption_key.is_none() {
                return Err(AudioError::Config(format!(
                    "{kind}: announce requires caption or caption_key"
                )));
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
        for (kind, ev) in &cfg.music_events {
            check_vol(ev.volume, kind)?;
            check_fade(ev.fade, kind)?;
            check_sound(&cfg.sounds, &ev.sound, kind)?;
        }
        for (kind, ev) in &cfg.stop_events {
            check_fade(ev.fade, kind)?;
            match (&ev.sound, ev.bus) {
                (Some(sound), None) => check_sound(&cfg.sounds, sound, kind)?,
                (None, Some(_)) => {}
                _ => {
                    return Err(AudioError::Config(format!(
                        "{kind}: a stop event names one of sound and bus"
                    )));
                }
            }
        }
        if let Some(score) = &cfg.score {
            score.validate(|name| cfg.sounds.contains_key(name))?;
            if cfg.music.is_some() {
                return Err(AudioError::Config("choose either music or score".into()));
            }
        }
        Ok(cfg)
    }
    pub fn from_file(path: &Path) -> Result<AudioConfig, AudioError> {
        Self::from_json(&std::fs::read_to_string(path)?)
    }
}

/// Playback path selected at score startup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScoreMode {
    Synchronized,
    Crossfade,
}

pub struct AudioPlayer<B: AudioBackend> {
    score_mode: Option<ScoreMode>,
    fallback_section: Option<String>,
    backend: B,
    config: AudioConfig,
    sounds: BTreeMap<String, Arc<SoundData>>,
    streams: BTreeMap<String, Arc<StreamedSound>>,
    /// The music volume to give back while music is silenced for another app's audio.
    silenced_music: Option<f32>,
}

impl<B: AudioBackend> AudioPlayer<B> {
    pub fn new(mut backend: B, config: AudioConfig) -> AudioPlayer<B> {
        backend.set_volume(Bus::Master, config.volumes.master);
        backend.set_volume(Bus::Music, config.volumes.music);
        backend.set_volume(Bus::Sfx, config.volumes.sfx);
        let (sounds, streams) = (BTreeMap::new(), BTreeMap::new());
        Self {
            backend,
            config,
            sounds,
            streams,
            silenced_music: None,
            score_mode: None,
            fallback_section: None,
        }
    }
    /// Loads WAV or Ogg Vorbis bytes. An Ogg sound the config's `stream` section picks keeps only its compressed
    /// bytes and is decoded as it plays; every other sound is decoded now. Bytes that do not decode leave a sound
    /// already loaded under `name` in place, so a half-saved file during hot reload never silences it. Replacing a
    /// loaded sound stops its playing copies, the music included when it is that sound; the next play uses the new
    /// data.
    pub fn load_sound_bytes(&mut self, name: &str, bytes: &[u8]) -> Result<(), AudioError> {
        let score_asset = self.config.score.as_ref().is_some_and(|s| {
            s.sections
                .values()
                .flat_map(|section| &section.layers)
                .any(|l| l.sound == name)
                || s.cues.values().any(|c| c.stinger.as_deref() == Some(name))
        });
        let mut streamed = None;
        let decoded = if bytes.starts_with(b"OggS") {
            let sound = Arc::new(StreamedSound::from_ogg(bytes)?);
            if !score_asset && self.config.stream.streams(name, sound.seconds()) {
                streamed = Some(sound);
                None
            } else {
                Some(sound.decode_all()?)
            }
        } else {
            Some(decode_bytes(bytes)?)
        };
        // Backends match playing copies by their data, so stop the old data's copies now: after the swap a stop or a
        // fade by name would miss them, and a looping sound would play on.
        if let Some(old) = self.sounds.remove(name) {
            self.backend.stop_sound(name, &old);
        }
        if let Some(old) = self.streams.remove(name) {
            self.backend.stop_stream(name, &old);
        }
        if let Some(sound) = streamed {
            self.streams.insert(name.into(), sound);
        }
        if let Some(data) = decoded {
            self.sounds.insert(name.into(), data.into());
        }
        if score_asset && self.score_mode.is_some() {
            self.start_configured_music();
        }
        Ok(())
    }
    pub fn load_sounds_from_dir(&mut self, dir: &Path) -> Result<(), AudioError> {
        for (name, rel) in self.config.sounds.clone() {
            self.load_sound_bytes(&name, &std::fs::read(dir.join(rel))?)?;
        }
        Ok(())
    }
    /// Whether the sound called `name` was loaded to stream from its compressed bytes.
    pub fn is_streamed(&self, name: &str) -> bool {
        self.streams.contains_key(name)
    }
    pub fn score_mode(&self) -> Option<ScoreMode> {
        self.score_mode
    }

    /// Resolve the complete score before replacing any currently playing music.
    pub fn start_score(&mut self) -> Result<ScoreMode, AudioError> {
        let score = self
            .config
            .score
            .as_ref()
            .ok_or_else(|| AudioError::Config("no score configured".into()))?;
        let player = crate::score::ScorePlayer::new(score, &self.sounds)?;
        let mode = if self.backend.start_score(player) {
            ScoreMode::Synchronized
        } else {
            let (sound, gain) = score.sections[&score.start].fallback();
            self.backend.play_music(sound, &self.sounds[sound], gain);
            ScoreMode::Crossfade
        };
        self.fallback_section = (mode == ScoreMode::Crossfade).then(|| score.start.clone());
        self.score_mode = Some(mode);
        Ok(mode)
    }

    fn score_event(&mut self, kind: &str, value: i32) {
        let (Some(mode), Some(score)) = (self.score_mode, &self.config.score) else {
            return;
        };
        let cue = score.cues.get(kind);
        let intensity =
            (score.intensity.as_deref() == Some(kind)).then_some(value.clamp(0, 100) as f32 / 100.);
        if cue.is_none() && intensity.is_none() {
            return;
        }
        match mode {
            ScoreMode::Synchronized => self.backend.score_event(kind, intensity),
            ScoreMode::Crossfade => {
                if let Some(name) = cue.and_then(|c| c.section.as_ref()) {
                    if self.fallback_section.as_ref() == Some(name) {
                        return;
                    }
                    self.fallback_section = Some(name.clone());
                    let (sound, gain) = score.sections[name].fallback();
                    self.backend.crossfade_music(
                        sound,
                        &self.sounds[sound],
                        gain,
                        score.fade_seconds,
                    );
                }
            }
        }
    }

    pub fn start_configured_music(&mut self) {
        if self.config.score.is_some() {
            if let Err(e) = self.start_score() {
                eprintln!("cannot start score: {e}");
            }
            return;
        }
        let Some(m) = &self.config.music else { return };
        if let Some(data) = self.sounds.get(&m.sound) {
            self.backend.play_music(&m.sound, data, m.volume);
        } else if let Some(sound) = self.streams.get(&m.sound) {
            self.backend.play_music_stream(&m.sound, sound, m.volume);
        }
    }
    pub fn stop_music(&mut self) {
        self.score_mode = None;
        self.backend.stop_music();
    }
    /// Makes the loaded sound `name` the music, crossfading over `seconds` (at once for 0).
    pub fn crossfade_music(&mut self, name: &str, volume: f32, seconds: f32) {
        if let Some(data) = self.sounds.get(name) {
            self.score_mode = None;
            self.backend.crossfade_music(name, data, volume, seconds);
        } else if let Some(sound) = self.streams.get(name) {
            self.score_mode = None;
            self.backend
                .crossfade_music_stream(name, sound, volume, seconds);
        }
    }
    fn forget_fallback(&mut self, name: &str) {
        if self.score_mode == Some(ScoreMode::Crossfade)
            && let (Some(section), Some(score)) = (&self.fallback_section, &self.config.score)
            && score.sections[section].fallback().0 == name
        {
            self.fallback_section = None;
        }
    }
    /// Stops every playing instance of the loaded sound `name`, streamed or not.
    pub fn stop_sound(&mut self, name: &str) {
        self.forget_fallback(name);
        if let Some(data) = self.sounds.get(name) {
            self.backend.stop_sound(name, data);
        } else if let Some(sound) = self.streams.get(name) {
            self.backend.stop_stream(name, sound);
        }
    }
    /// Fades every playing instance of the loaded sound `name`, streamed or not and the music included when it is
    /// that track, to silence over `seconds` (at once for 0), leaving every other sound alone.
    pub fn fade_sound(&mut self, name: &str, seconds: f32) {
        self.forget_fallback(name);
        if let Some(data) = self.sounds.get(name) {
            self.backend.fade_sound(name, data, seconds);
        } else if let Some(sound) = self.streams.get(name) {
            self.backend.fade_stream(name, sound, seconds);
        }
    }
    /// Fades everything on `bus` to silence over `seconds` (at once for 0).
    pub fn fade_bus(&mut self, bus: Bus, seconds: f32) {
        if bus != Bus::Sfx {
            self.score_mode = None;
        }
        self.backend.fade_bus(bus, seconds);
    }
    fn commands(&mut self, kind: &str) {
        let stopped: Vec<String> = (self.config.events.values())
            .filter(|ev| ev.stop_on.contains(kind))
            .map(|ev| ev.sound.clone())
            .collect();
        for sound in stopped {
            self.stop_sound(&sound);
        }
        if let Some(stop) = self.config.stop_events.get(kind).cloned() {
            match (stop.sound, stop.bus) {
                (Some(sound), _) => self.fade_sound(&sound, stop.fade),
                (None, Some(bus)) => self.fade_bus(bus, stop.fade),
                (None, None) => {}
            }
        }
        if let Some(music) = self.config.music_events.get(kind).cloned() {
            self.crossfade_music(&music.sound, music.volume, music.fade);
        }
    }
    fn trigger(
        &mut self,
        kind: &str,
        value: i32,
        gain_pan: impl FnOnce(&EventSound) -> Option<(f32, f32)>,
    ) {
        self.commands(kind);
        self.score_event(kind, value);
        let Some(ev) = self.config.events.get(kind) else {
            return;
        };
        let Some((gain, pan)) = gain_pan(ev) else {
            return;
        };
        let params = PlayParams {
            bus: ev.bus,
            volume: ev.volume * gain,
            pan,
            looping: ev.looping,
        };
        let name = ev.sound.clone();
        if params.looping {
            self.stop_sound(&name);
        }
        if let Some(data) = self.sounds.get(&name) {
            self.backend.play_one_shot(&name, data, params);
        } else if let Some(sound) = self.streams.get(&name) {
            self.backend.play_stream(&name, sound, params);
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
            self.trigger(ev.kind, ev.value, |sound| {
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
            self.trigger(&ev.kind, ev.value, |sound| {
                Some((1.0, sound.legacy_pan(ev.id, hw)))
            });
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
            self.trigger(ev.kind, ev.value, |sound| {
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
            self.trigger(&ev.kind, ev.value, |sound| {
                sound.spatial_gain_pan(ev.id, positions.get(&i), listener, half_width)
            });
        }
    }

    /// Plays live events with 2D or 3D positions and active 2D/3D listeners.
    pub fn handle_events_at_3d(
        &mut self,
        events: &[Event],
        pos2: &EventPositions,
        pos3: &EventPositions3d,
        listener2: WorldPos,
        half_width: f32,
        listener3: Option<(WorldPos3, QuatFx)>,
    ) {
        let items = events.iter().map(|e| (e.kind, e.id, e.value));
        self.trigger_list_3d(items, pos2, pos3, listener2, half_width, listener3);
    }

    /// Plays one replay tick with recorded 2D or 3D positions and active 2D/3D listeners.
    pub fn handle_event_records_at_3d(
        &mut self,
        events: &[EventRecord],
        pos2: &EventPositions,
        pos3: &EventPositions3d,
        listener2: WorldPos,
        half_width: f32,
        listener3: Option<(WorldPos3, QuatFx)>,
    ) {
        let items = events.iter().map(|e| (e.kind.as_str(), e.id, e.value));
        self.trigger_list_3d(items, pos2, pos3, listener2, half_width, listener3);
    }

    fn trigger_list_3d<'a>(
        &mut self,
        items: impl Iterator<Item = (&'a str, u32, i32)>,
        pos2: &EventPositions,
        pos3: &EventPositions3d,
        l2: WorldPos,
        hw: f32,
        l3: Option<(WorldPos3, QuatFx)>,
    ) {
        for (i, (kind, id, value)) in items.enumerate() {
            self.trigger(kind, value, |s| {
                s.spatial_gain_pan_3d(id, pos2.get(&i), pos3.get(&i), l2, hw, l3)
            });
        }
    }
    pub fn set_volume(&mut self, bus: Bus, volume: f32) {
        match (&mut self.silenced_music, bus) {
            (Some(wanted), Bus::Music) => *wanted = crate::mixer::clamp_unit(volume),
            _ => self.backend.set_volume(bus, volume),
        }
    }
    pub fn volume(&self, bus: Bus) -> f32 {
        match (self.silenced_music, bus) {
            (Some(wanted), Bus::Music) => wanted,
            _ => self.backend.volume(bus),
        }
    }
    /// Replaces `bus`'s effect chain on the backend (clamped to `MAX_BUS_EFFECTS`).
    pub fn set_effects(&mut self, bus: Bus, effects: &[Effect]) {
        self.backend.set_effects(bus, effects);
    }
    /// The effect chain currently set for `bus`.
    pub fn effects(&self, bus: Bus) -> &[Effect] {
        self.backend.effects(bus)
    }
    /// Silences the music bus while another app's audio plays (true), keeping its volume to give back (false).
    pub fn silence_music(&mut self, silent: bool) {
        match (silent, self.silenced_music) {
            (true, None) => {
                self.silenced_music = Some(self.backend.volume(Bus::Music));
                self.backend.set_volume(Bus::Music, 0.0);
            }
            (false, Some(wanted)) => {
                self.silenced_music = None;
                self.backend.set_volume(Bus::Music, wanted);
            }
            _ => {}
        }
    }
    /// Opens the backend's output stream again, as after an interruption or a route change.
    pub fn restart(&mut self) -> Result<(), AudioError> {
        self.backend.restart()
    }
    pub fn unlock(&mut self) {
        self.backend.unlock();
    }
    /// The configuration the player was built with.
    pub fn config(&self) -> &AudioConfig {
        &self.config
    }
    /// Starts or replaces directed voice `id` reading `source` on `params.bus` at `params.volume`. Forwards to
    /// the backend and records nothing itself.
    pub fn play_directed(&mut self, id: u32, source: PcmSource, params: PlayParams) {
        self.backend.play_directed(id, source, params);
    }

    /// Pauses directed voice `id`, keeping its buffer.
    pub fn pause_directed(&mut self, id: u32) {
        self.backend.control_directed(id, DirectedCmd::Pause);
    }

    /// Resumes directed voice `id`.
    pub fn resume_directed(&mut self, id: u32) {
        self.backend.control_directed(id, DirectedCmd::Resume);
    }

    /// Seeks directed voice `id` to stereo frame `frame`.
    pub fn seek_directed(&mut self, id: u32, frame: u64) {
        self.backend.control_directed(id, DirectedCmd::Seek(frame));
    }

    /// Sets whether directed voice `id` loops.
    pub fn set_directed_looping(&mut self, id: u32, looping: bool) {
        self.backend
            .control_directed(id, DirectedCmd::Loop(looping));
    }

    /// Sets directed voice `id`'s gain, before bus and master volumes.
    pub fn set_directed_volume(&mut self, id: u32, volume: f32) {
        self.backend
            .control_directed(id, DirectedCmd::Volume(volume));
    }

    /// Stops directed voice `id`.
    pub fn stop_directed(&mut self, id: u32) {
        self.backend.control_directed(id, DirectedCmd::Stop);
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }
    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }
}
