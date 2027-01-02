//! Audio playback backend trait and headless `NullBackend`.

use crate::effects::{BusEffectSpecs, Effect};
use crate::mixer::{Bus, BusVolumes, PlayParams};
use crate::sound::{AudioError, SoundData};
use crate::stream::{PcmSource, StreamedSound};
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

/// Computes the source frame offset when migrating a native Web Audio voice into the software `Mixer` after `elapsed_seconds` of playback, or `None` when a non-looping sound has ended.
pub fn web_migration_frame(
    elapsed_seconds: f64,
    sample_rate: u32,
    frames: usize,
    looping: bool,
) -> Option<f64> {
    if frames == 0 {
        return None;
    }
    if elapsed_seconds.is_infinite() && elapsed_seconds.is_sign_positive() {
        return looping.then_some(0.0);
    }
    let elapsed = if elapsed_seconds.is_finite() && elapsed_seconds > 0.0 {
        elapsed_seconds
    } else {
        0.0
    };
    let pos = elapsed * f64::from(sample_rate);
    if !pos.is_finite() {
        return looping.then_some(0.0);
    }
    let len = frames as f64;
    if looping {
        Some(pos % len)
    } else if pos < len {
        Some(pos)
    } else {
        None
    }
}

/// A control for one directed voice, or the record of one being started.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DirectedCmd {
    /// Recorded by `play_directed`: the source itself is not kept in the command log.
    Start {
        bus: Bus,
        volume: f32,
        looping: bool,
    },
    /// Pauses the voice, keeping its buffer.
    Pause,
    /// Resumes a paused voice.
    Resume,
    /// Seeks the producer to stereo frame `u64`.
    Seek(u64),
    /// Sets whether the producer loops.
    Loop(bool),
    /// Sets the voice's gain.
    Volume(f32),
    /// Removes the voice.
    Stop,
}

/// A stop, fade or directed control a backend was asked for, kept by a recording `NullBackend`.
#[derive(Clone, Debug, PartialEq)]
pub enum AudioCommand {
    StopSound { sound: String },
    FadeBus { bus: Bus, seconds: f32 },
    FadeSound { sound: String, seconds: f32 },
    CrossfadeMusic { sound: String, seconds: f32 },
    Directed { id: u32, cmd: DirectedCmd },
}

pub trait AudioBackend {
    /// Return false to use ordinary crossfades.
    fn start_score(&mut self, _score: crate::score::ScorePlayer) -> bool {
        false
    }
    fn score_event(&mut self, _kind: &str, _intensity: Option<f32>) {}

    fn play_one_shot(&mut self, name: &str, sound: &Arc<SoundData>, params: PlayParams);
    fn play_music(&mut self, name: &str, sound: &Arc<SoundData>, volume: f32);
    fn stop_music(&mut self);
    fn set_volume(&mut self, bus: Bus, volume: f32);
    fn volume(&self, bus: Bus) -> f32;
    /// Replaces `bus`'s effect chain (at most `MAX_BUS_EFFECTS`; extra effects are ignored). A backend without mixer effects ignores it.
    fn set_effects(&mut self, _bus: Bus, _effects: &[Effect]) {}
    /// The effect chain set for `bus`, or empty when the backend does not store effects.
    fn effects(&self, _bus: Bus) -> &[Effect] {
        &[]
    }
    fn unlock(&mut self) {}
    /// Stops every playing instance of the sound called `name`. A backend that cannot does nothing.
    fn stop_sound(&mut self, _name: &str, _sound: &Arc<SoundData>) {}
    /// Fades every playing instance of the sound called `name`, the music included when it is that sound, to silence
    /// over `seconds`, then stops it, leaving every other sound alone. A backend that cannot fade stops it at once.
    fn fade_sound(&mut self, name: &str, sound: &Arc<SoundData>, _seconds: f32) {
        self.stop_sound(name, sound);
    }
    /// Fades everything playing on `bus` (everything for `Master`) to silence over `seconds`, then stops it; zero
    /// seconds stops it at once. A backend that cannot fade stops the music for the music and master buses.
    fn fade_bus(&mut self, bus: Bus, _seconds: f32) {
        if bus != Bus::Sfx {
            self.stop_music();
        }
    }
    /// Switches the music to `sound`, fading the old music out and the new one in over `seconds`. A backend that
    /// cannot fade switches at once.
    fn crossfade_music(&mut self, name: &str, sound: &Arc<SoundData>, volume: f32, _seconds: f32) {
        self.play_music(name, sound, volume);
    }
    /// Plays a sound decoded as it plays. Backends that cannot stream decode it whole and play it as a one-shot.
    fn play_stream(&mut self, name: &str, sound: &Arc<StreamedSound>, params: PlayParams) {
        if let Ok(pcm) = sound.decode_all() {
            self.play_one_shot(name, &Arc::new(pcm), params);
        }
    }
    /// Loops a streamed sound as the music. Backends that cannot stream decode it whole and play it as music.
    fn play_music_stream(&mut self, name: &str, sound: &Arc<StreamedSound>, volume: f32) {
        if let Ok(pcm) = sound.decode_all() {
            self.play_music(name, &Arc::new(pcm), volume);
        }
    }
    /// Stops every playing instance of the streamed sound called `name`. A backend that cannot does nothing.
    fn stop_stream(&mut self, _name: &str, _sound: &Arc<StreamedSound>) {}
    /// Fades every playing instance of the streamed sound called `name` like `fade_sound`. A backend that cannot fade
    /// stops it at once.
    fn fade_stream(&mut self, name: &str, sound: &Arc<StreamedSound>, _seconds: f32) {
        self.stop_stream(name, sound);
    }
    /// Switches the music to a streamed sound, fading over `seconds` like `crossfade_music`. A backend that cannot
    /// fade switches at once.
    fn crossfade_music_stream(
        &mut self,
        name: &str,
        sound: &Arc<StreamedSound>,
        volume: f32,
        _seconds: f32,
    ) {
        self.play_music_stream(name, sound, volume);
    }
    /// Opens the output stream again, keeping what is playing, after the platform stopped it or moved the output.
    fn restart(&mut self) -> Result<(), AudioError> {
        Ok(())
    }
    /// Starts or replaces directed voice `id` reading `source` on `params.bus` at `params.volume`, before bus
    /// and master volumes and bus effects. A backend that cannot play directed audio ignores it.
    fn play_directed(&mut self, _id: u32, _source: PcmSource, _params: PlayParams) {}
    /// Applies a control to directed voice `id`; `Stop` removes it. `Start` is ignored here: only
    /// `play_directed` starts a voice. A backend that cannot play directed audio ignores it.
    fn control_directed(&mut self, _id: u32, _cmd: DirectedCmd) {}
}

impl AudioBackend for Box<dyn AudioBackend> {
    fn start_score(&mut self, score: crate::score::ScorePlayer) -> bool {
        (**self).start_score(score)
    }
    fn score_event(&mut self, kind: &str, intensity: Option<f32>) {
        (**self).score_event(kind, intensity)
    }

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
    fn set_effects(&mut self, bus: Bus, effects: &[Effect]) {
        (**self).set_effects(bus, effects);
    }
    fn effects(&self, bus: Bus) -> &[Effect] {
        (**self).effects(bus)
    }
    fn unlock(&mut self) {
        (**self).unlock();
    }
    fn stop_sound(&mut self, name: &str, sound: &Arc<SoundData>) {
        (**self).stop_sound(name, sound);
    }
    fn fade_sound(&mut self, name: &str, sound: &Arc<SoundData>, seconds: f32) {
        (**self).fade_sound(name, sound, seconds);
    }
    fn fade_stream(&mut self, name: &str, sound: &Arc<StreamedSound>, seconds: f32) {
        (**self).fade_stream(name, sound, seconds);
    }
    fn fade_bus(&mut self, bus: Bus, seconds: f32) {
        (**self).fade_bus(bus, seconds);
    }
    fn crossfade_music(&mut self, name: &str, sound: &Arc<SoundData>, volume: f32, seconds: f32) {
        (**self).crossfade_music(name, sound, volume, seconds);
    }
    fn play_stream(&mut self, name: &str, sound: &Arc<StreamedSound>, params: PlayParams) {
        (**self).play_stream(name, sound, params);
    }
    fn play_music_stream(&mut self, name: &str, sound: &Arc<StreamedSound>, volume: f32) {
        (**self).play_music_stream(name, sound, volume);
    }
    fn stop_stream(&mut self, name: &str, sound: &Arc<StreamedSound>) {
        (**self).stop_stream(name, sound);
    }
    fn crossfade_music_stream(
        &mut self,
        name: &str,
        sound: &Arc<StreamedSound>,
        volume: f32,
        seconds: f32,
    ) {
        (**self).crossfade_music_stream(name, sound, volume, seconds);
    }
    fn restart(&mut self) -> Result<(), AudioError> {
        (**self).restart()
    }
    fn play_directed(&mut self, id: u32, source: PcmSource, params: PlayParams) {
        (**self).play_directed(id, source, params);
    }
    fn control_directed(&mut self, id: u32, cmd: DirectedCmd) {
        (**self).control_directed(id, cmd);
    }
}

#[derive(Debug, Default)]
pub struct NullBackend {
    record: bool,
    recorded: Vec<PlayedCommand>,
    commands: Vec<AudioCommand>,
    volumes: BusVolumes,
    effects: BusEffectSpecs,
    music: Option<String>,
    restarts: usize,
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
        self.commands.clear();
    }
    /// The stops and fades asked for while recording, in order.
    pub fn commands(&self) -> &[AudioCommand] {
        &self.commands
    }
    fn command(&mut self, command: AudioCommand) {
        if self.record {
            self.commands.push(command);
        }
    }
    fn stop_named(&mut self, name: &str) {
        if self.music.as_deref() == Some(name) {
            self.music = None;
        }
        self.command(AudioCommand::StopSound { sound: name.into() });
    }
    fn fade_named(&mut self, name: &str, seconds: f32) {
        if seconds <= 0.0 {
            return self.stop_named(name);
        }
        if self.music.as_deref() == Some(name) {
            self.music = None;
        }
        let sound = name.into();
        self.command(AudioCommand::FadeSound { sound, seconds });
    }
    /// How many times `restart` was called.
    pub fn restarts(&self) -> usize {
        self.restarts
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
    fn play_stream(&mut self, name: &str, _sound: &Arc<StreamedSound>, p: PlayParams) {
        if self.record {
            self.push(name, p.bus, p.volume, p.pan, p.looping);
        }
    }
    fn play_music_stream(&mut self, name: &str, _sound: &Arc<StreamedSound>, volume: f32) {
        if self.record {
            self.music = Some(name.to_string());
            self.push(name, Bus::Music, volume, 0.0, true);
        }
    }
    fn set_volume(&mut self, bus: Bus, volume: f32) {
        self.volumes.set(bus, volume);
    }
    fn volume(&self, bus: Bus) -> f32 {
        self.volumes.get(bus)
    }
    fn set_effects(&mut self, bus: Bus, effects: &[Effect]) {
        self.effects.set(bus, effects);
    }
    fn effects(&self, bus: Bus) -> &[Effect] {
        self.effects.get(bus)
    }
    fn stop_sound(&mut self, name: &str, _sound: &Arc<SoundData>) {
        self.stop_named(name);
    }
    fn stop_stream(&mut self, name: &str, _sound: &Arc<StreamedSound>) {
        self.stop_named(name);
    }
    fn fade_sound(&mut self, name: &str, _sound: &Arc<SoundData>, seconds: f32) {
        self.fade_named(name, seconds);
    }
    fn fade_stream(&mut self, name: &str, _sound: &Arc<StreamedSound>, seconds: f32) {
        self.fade_named(name, seconds);
    }
    fn fade_bus(&mut self, bus: Bus, seconds: f32) {
        if bus != Bus::Sfx {
            self.music = None;
        }
        self.command(AudioCommand::FadeBus { bus, seconds });
    }
    fn crossfade_music(&mut self, name: &str, sound: &Arc<SoundData>, volume: f32, seconds: f32) {
        self.play_music(name, sound, volume);
        let sound = name.into();
        self.command(AudioCommand::CrossfadeMusic { sound, seconds });
    }
    fn crossfade_music_stream(
        &mut self,
        name: &str,
        sound: &Arc<StreamedSound>,
        volume: f32,
        seconds: f32,
    ) {
        self.play_music_stream(name, sound, volume);
        let sound = name.into();
        self.command(AudioCommand::CrossfadeMusic { sound, seconds });
    }
    fn restart(&mut self) -> Result<(), AudioError> {
        self.restarts += 1;
        Ok(())
    }
    fn play_directed(&mut self, id: u32, _source: PcmSource, params: PlayParams) {
        let cmd = DirectedCmd::Start {
            bus: params.bus,
            volume: params.volume,
            looping: params.looping,
        };
        self.command(AudioCommand::Directed { id, cmd });
    }
    fn control_directed(&mut self, id: u32, cmd: DirectedCmd) {
        if matches!(cmd, DirectedCmd::Start { .. }) {
            return;
        }
        self.command(AudioCommand::Directed { id, cmd });
    }
}

/// Offline output for tools and tests. Only rendering advances playback.
pub struct RenderBackend(crate::Mixer);

impl RenderBackend {
    pub fn new(rate: u32) -> Self {
        Self(crate::Mixer::new(rate))
    }
    pub fn render_stereo(&mut self, out: &mut [f32]) {
        self.0.render_stereo(out);
    }
}

impl AudioBackend for RenderBackend {
    fn start_score(&mut self, score: crate::score::ScorePlayer) -> bool {
        self.0.start_score(score);
        true
    }
    fn score_event(&mut self, kind: &str, intensity: Option<f32>) {
        self.0.score_event(kind, intensity);
    }
    fn play_one_shot(&mut self, _: &str, sound: &Arc<SoundData>, params: PlayParams) {
        self.0.play_one_shot(sound.clone(), params);
    }
    fn play_music(&mut self, _: &str, sound: &Arc<SoundData>, volume: f32) {
        self.0.play_music(sound.clone(), volume);
    }
    fn stop_music(&mut self) {
        self.0.stop_music();
    }
    fn set_volume(&mut self, bus: Bus, volume: f32) {
        self.0.set_volume(bus, volume);
    }
    fn volume(&self, bus: Bus) -> f32 {
        self.0.volume(bus)
    }
    fn set_effects(&mut self, bus: Bus, effects: &[Effect]) {
        self.0.set_effects(bus, effects);
    }
    fn effects(&self, bus: Bus) -> &[Effect] {
        self.0.effects(bus)
    }
    fn stop_sound(&mut self, _: &str, sound: &Arc<SoundData>) {
        self.0.stop_sound(sound);
    }
    fn fade_sound(&mut self, _: &str, sound: &Arc<SoundData>, seconds: f32) {
        self.0.fade_sound(sound, seconds);
    }
    fn fade_bus(&mut self, bus: Bus, seconds: f32) {
        self.0.fade_bus(bus, seconds);
    }
    fn crossfade_music(&mut self, _: &str, sound: &Arc<SoundData>, volume: f32, seconds: f32) {
        self.0.crossfade_music(sound.clone(), volume, seconds);
    }
}
