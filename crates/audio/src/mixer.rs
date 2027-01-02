//! Pure-Rust stereo bus mixer with linear resampling, mono equal-power panning, and stereo balance.

use crate::backend::DirectedCmd;
use crate::effects::{BusEffects, Effect, bus_index};
use crate::sound::{SoundData, clamp_finite};
use crate::stream::{PcmSource, StreamDecoder, StreamedSound};
use serde::{Deserialize, Serialize};
use std::{f32::consts::FRAC_PI_4, sync::Arc};

/// Maximum number of concurrent one-shot voices kept in the mixer.
pub const MAX_VOICES: usize = 64;
/// Maximum number of concurrent streamed one-shots; the oldest is dropped to start another.
pub const MAX_STREAMS: usize = 8;
const MIX_CHUNK_SAMPLES: usize = 512;
pub(crate) fn clamp_unit(v: f32) -> f32 {
    clamp_finite(v, 0.0, 1.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bus {
    Master,
    Music,
    Sfx,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BusVolumes {
    pub master: f32,
    pub music: f32,
    pub sfx: f32,
}

impl Default for BusVolumes {
    fn default() -> BusVolumes {
        Self {
            master: 1.0,
            music: 1.0,
            sfx: 1.0,
        }
    }
}

impl BusVolumes {
    pub fn set(&mut self, bus: Bus, volume: f32) {
        let v = clamp_unit(volume);
        match bus {
            Bus::Master => self.master = v,
            Bus::Music => self.music = v,
            Bus::Sfx => self.sfx = v,
        }
    }
    pub fn get(&self, bus: Bus) -> f32 {
        match bus {
            Bus::Master => self.master,
            Bus::Music => self.music,
            Bus::Sfx => self.sfx,
        }
    }
    pub fn effective(&self, bus: Bus) -> f32 {
        let b = if bus == Bus::Master {
            1.0
        } else {
            clamp_unit(self.get(bus))
        };
        clamp_unit(self.master) * b
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayParams {
    pub bus: Bus,
    pub volume: f32,
    pub pan: f32,
    pub looping: bool,
}

pub fn pan_from_world_x(sound_x: f32, listener_x: f32, half_width: f32) -> f32 {
    let d = sound_x - listener_x;
    if !(d.is_finite() && half_width.is_finite() && half_width > 0.0) {
        return 0.0;
    }
    (d / half_width).clamp(-1.0, 1.0)
}

/// Equal-power stereo gains `[left, right]` for mono sources.
///
/// At the centre (`pan = 0.0`), both channels receive `1 / sqrt(2)` (about -3 dB) so the summed
/// acoustic power (`L^2 + R^2 = 1`) stays constant as a mono source pans across the stereo field.
pub fn pan_gains(pan: f32) -> [f32; 2] {
    let angle = (clamp_finite(pan, -1.0, 1.0) + 1.0) * FRAC_PI_4;
    [angle.cos(), angle.sin()]
}

/// Balance-law gains `[left, right]` for stereo sources.
///
/// At the centre (`pan = 0.0`), both channels stay at unity `[1.0, 1.0]` (0 dB) so stereo audio
/// is not attenuated by 3 dB. Panning left attenuates the right channel toward 0 and vice versa.
pub fn stereo_balance_gains(pan: f32) -> [f32; 2] {
    let p = clamp_finite(pan, -1.0, 1.0);
    [1.0 - p.max(0.0), 1.0 + p.min(0.0)]
}

struct Voice {
    music: bool,
    sound: Arc<SoundData>,
    params: PlayParams,
    pos: f64,
    started_at: u64,
    fade: Option<Fade>,
}

/// A gain ramp on one voice: `gain` changes by `step` every output frame. A voice fading down is dropped at zero;
/// one fading up stops ramping at one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Fade {
    gain: f64,
    step: f64,
}

impl Fade {
    fn over(seconds: f32, rate: u32, up: bool) -> Fade {
        let frames = if seconds.is_finite() && seconds > 0.0 {
            (f64::from(seconds) * f64::from(rate.max(1))).max(1.0)
        } else {
            1.0
        };
        let step = (1.0 / frames).max(f64::EPSILON);
        match up {
            true => Fade { gain: 0.0, step },
            false => Fade {
                gain: 1.0,
                step: -step,
            },
        }
    }
    /// This frame's gain from an optional ramp, advancing it, and whether the voice plays on: a fade down ends the
    /// voice at silence and a fade up stops ramping at one.
    pub(crate) fn advance(fade: &mut Option<Fade>) -> (f32, bool) {
        let Some(f) = fade.as_mut() else {
            return (1.0, true);
        };
        let g = f.gain as f32;
        f.gain = (f.gain + f.step).clamp(0.0, 1.0);
        let (down, up) = (f.step < 0.0 && f.gain <= 0.0, f.step > 0.0 && f.gain >= 1.0);
        if up {
            *fade = None;
        }
        (g, !down)
    }
    /// A ramp from `fade`'s current gain (one without a ramp) down to silence over `seconds`.
    pub(crate) fn down_from(fade: Option<Fade>, seconds: f32, rate: u32) -> Fade {
        let gain = fade.map_or(1.0, |f| f.gain);
        Fade {
            gain,
            step: Fade::over(seconds, rate, false).step,
        }
    }
    /// A ramp from `gain` up to full volume (`1.0`) over `seconds`, or `None` if no representable ramp is needed.
    fn up_from(gain: f32, seconds: f32, rate: u32) -> Option<Fade> {
        let gain = f64::from(clamp_unit(gain));
        if !(seconds.is_finite() && seconds > 0.0) || gain >= 1.0 {
            return None;
        }
        let frames = (f64::from(seconds) * f64::from(rate.max(1))).max(1.0);
        let step = (1.0 - gain) / frames;
        if !(step.is_finite() && step >= f64::EPSILON) {
            return None;
        }
        Some(Fade { gain, step })
    }
}

fn mix_voice(v: &mut Voice, out: &mut [f32], out_rate: u32, volumes: BusVolumes) -> bool {
    let frames = v.sound.frames();
    if frames == 0 {
        return false;
    }
    let step = f64::from(v.sound.sample_rate) / f64::from(out_rate.max(1));
    let gain = volumes.effective(v.params.bus) * clamp_unit(v.params.volume);
    let raw_pan = if v.sound.channels == 1 {
        pan_gains(v.params.pan)
    } else {
        stereo_balance_gains(v.params.pan)
    };
    let pan = raw_pan.map(|p| p * gain);
    let (s, ch) = (&v.sound.samples, usize::from(v.sound.channels));
    let at = |i: usize| [s[i * ch], s[i * ch + ch - 1]];
    for chunk in out.chunks_exact_mut(2) {
        if v.pos >= frames as f64 && !v.params.looping {
            return false;
        }
        v.pos %= frames as f64;
        let (i0, frac) = (v.pos as usize, (v.pos - v.pos.floor()) as f32);
        let i1 = [(i0 + 1).min(frames - 1), (i0 + 1) % frames][usize::from(v.params.looping)];
        let (a, b) = (at(i0), at(i1));
        let (ramp, plays) = Fade::advance(&mut v.fade);
        for c in 0..2 {
            chunk[c] += (a[c] + (b[c] - a[c]) * frac) * pan[c] * ramp;
        }
        v.pos += step;
        if !plays {
            return false;
        }
    }
    v.params.looping || v.pos < frames as f64
}

/// A voice decoded from a `StreamDecoder` as it plays: the frames either side of the read position.
struct StreamVoice {
    music: bool,
    dec: StreamDecoder,
    params: PlayParams,
    frac: f64,
    a: Option<[f32; 2]>,
    b: Option<[f32; 2]>,
    fade: Option<Fade>,
}

impl StreamVoice {
    fn new(mut dec: StreamDecoder, params: PlayParams) -> StreamVoice {
        let (a, b) = (dec.next_frame(), dec.next_frame());
        let frac = 0.0;
        StreamVoice {
            music: false,
            dec,
            params,
            frac,
            a,
            b,
            fade: None,
        }
    }

    /// Mixes into `out` the way `mix_voice` does a decoded sound; false once the stream has ended.
    fn mix(&mut self, out: &mut [f32], out_rate: u32, volumes: BusVolumes) -> bool {
        let sound = self.dec.sound();
        let step = f64::from(sound.sample_rate()) / f64::from(out_rate.max(1));
        let gain = volumes.effective(self.params.bus) * clamp_unit(self.params.volume);
        let pan = if sound.channels() == 1 {
            pan_gains(self.params.pan)
        } else {
            stereo_balance_gains(self.params.pan)
        };
        let pan = pan.map(|p| p * gain);
        for chunk in out.chunks_exact_mut(2) {
            let Some(a) = self.a else { return false };
            let (b, f) = (self.b.unwrap_or(a), self.frac as f32);
            let (ramp, plays) = Fade::advance(&mut self.fade);
            for c in 0..2 {
                chunk[c] += (a[c] + (b[c] - a[c]) * f) * pan[c] * ramp;
            }
            if !plays {
                return false;
            }
            self.frac += step;
            while self.frac >= 1.0 && self.a.is_some() {
                self.frac -= 1.0;
                self.a = self.b;
                self.b = self.b.and_then(|_| self.dec.next_frame());
            }
        }
        self.a.is_some()
    }
}

/// A voice reading a directed `PcmSource` at the source's own rate, resampled to the mixer's rate with the
/// `StreamVoice` step logic. The source's ring fills silence on underrun and ends only when it is ended and
/// drained, so an empty ring keeps the voice alive.
struct DirectedVoice {
    id: u32,
    source: PcmSource,
    params: PlayParams,
    frac: f64,
    a: Option<[f32; 2]>,
    b: Option<[f32; 2]>,
}

impl DirectedVoice {
    fn new(id: u32, source: PcmSource, params: PlayParams) -> DirectedVoice {
        source.set_looping(params.looping);
        let mut voice = DirectedVoice {
            id,
            source,
            params,
            frac: 0.0,
            a: None,
            b: None,
        };
        voice.prime();
        voice
    }

    /// Reads the next stereo frame from the source, or `None` once it is ended and drained.
    fn next_frame(&mut self) -> Option<[f32; 2]> {
        let mut pair = [0.0f32; 2];
        match self.source.read(&mut pair) {
            2 => Some([
                clamp_finite(pair[0], -1.0, 1.0),
                clamp_finite(pair[1], -1.0, 1.0),
            ]),
            _ => None,
        }
    }

    /// Drops the interpolation state and reads two fresh frames, as at the start and after a seek.
    fn prime(&mut self) {
        self.frac = 0.0;
        self.a = self.next_frame();
        self.b = match self.a {
            Some(_) => self.next_frame(),
            None => None,
        };
    }

    /// Mixes into `out` like `StreamVoice` mixes a streamed sound; false once the source is ended and drained.
    /// A paused source plays silence and consumes nothing.
    fn mix(&mut self, out: &mut [f32], out_rate: u32, volumes: BusVolumes) -> bool {
        if self.source.paused() {
            return true;
        }
        let step = f64::from(self.source.sample_rate().max(1)) / f64::from(out_rate.max(1));
        let gain = volumes.effective(self.params.bus) * clamp_unit(self.params.volume);
        let pan = stereo_balance_gains(self.params.pan).map(|p| p * gain);
        for chunk in out.chunks_exact_mut(2) {
            let Some(a) = self.a else { return false };
            let (b, f) = (self.b.unwrap_or(a), self.frac as f32);
            for c in 0..2 {
                chunk[c] += (a[c] + (b[c] - a[c]) * f) * pan[c];
            }
            self.frac += step;
            while self.frac >= 1.0 && self.a.is_some() {
                self.frac -= 1.0;
                self.a = self.b;
                self.b = match self.b {
                    Some(_) => self.next_frame(),
                    None => None,
                };
            }
        }
        self.a.is_some()
    }
}

pub struct Mixer {
    score: Option<crate::score::ScorePlayer>,
    score_fade: Option<Fade>,
    sample_rate: u32,
    volumes: BusVolumes,
    voices: Vec<Voice>,
    music: Option<Voice>,
    next_voice_seq: u64,
    streams: Vec<StreamVoice>,
    music_stream: Option<StreamVoice>,
    directed: Vec<DirectedVoice>,
    effects: [BusEffects; 3],
}

impl Default for Mixer {
    fn default() -> Mixer {
        Self::new(48_000)
    }
}

impl Mixer {
    pub fn new(sample_rate: u32) -> Mixer {
        Self {
            sample_rate: sample_rate.max(1),
            volumes: BusVolumes::default(),
            voices: Vec::with_capacity(MAX_VOICES),
            music: None,
            score: None,
            score_fade: None,
            next_voice_seq: 0,
            streams: Vec::with_capacity(MAX_STREAMS),
            music_stream: None,
            directed: Vec::with_capacity(Self::MAX_DIRECTED),
            effects: std::array::from_fn(|_| BusEffects::default()),
        }
    }
    /// Plays a streamed sound once (or looping, if `params.looping` and the decoder loops), decoding as it goes.
    pub fn play_stream(&mut self, decoder: StreamDecoder, params: PlayParams) {
        self.push_stream(StreamVoice::new(decoder, params));
    }
    fn push_stream(&mut self, voice: StreamVoice) {
        if self.streams.len() >= MAX_STREAMS {
            self.streams.remove(0);
        }
        self.streams.push(voice);
    }
    /// Replaces the music with a looping streamed sound.
    pub fn play_music_stream(&mut self, decoder: StreamDecoder, volume: f32) {
        let params = PlayParams {
            bus: Bus::Music,
            volume: clamp_unit(volume),
            pan: 0.0,
            looping: true,
        };
        self.music = None;
        if self.score_fade.is_none() {
            self.score = None;
        }
        let mut track = StreamVoice::new(decoder, params);
        track.music = true;
        self.music_stream = Some(track);
    }
    /// Starts a looping streamed sound as the music, crossfading from the music before it like `crossfade_music`.
    pub fn crossfade_music_stream(&mut self, decoder: StreamDecoder, volume: f32, seconds: f32) {
        self.fade_music(seconds);
        self.play_music_stream(decoder, volume);
        if let Some(m) = self.music_stream.as_mut().filter(|_| seconds > 0.0) {
            m.fade = Some(Fade::over(seconds, self.sample_rate, true));
        }
    }
    /// Streamed voices playing, music included.
    pub fn active_streams(&self) -> usize {
        self.streams.len() + usize::from(self.music_stream.is_some())
    }

    /// The most directed voices the mixer plays at once; a new id beyond this evicts the oldest.
    pub const MAX_DIRECTED: usize = 4;

    /// Starts or replaces directed voice `id`: `params.bus` routes it, `params.volume` scales it and
    /// `params.looping` sets the source's looping. When every directed voice is in use and `id` is new, the
    /// oldest directed voice is evicted and its source dropped.
    pub fn play_directed(&mut self, id: u32, source: PcmSource, params: PlayParams) {
        let voice = DirectedVoice::new(id, source, params);
        if let Some(slot) = self.directed.iter_mut().find(|v| v.id == id) {
            *slot = voice;
            return;
        }
        if self.directed.len() >= Self::MAX_DIRECTED {
            self.directed.remove(0);
        }
        self.directed.push(voice);
    }

    /// Applies a control to directed voice `id`: `Start` is ignored, `Stop` removes the voice, `Seek` drops the
    /// voice's interpolation state so the next block starts at the new origin, and the rest reach the source or
    /// the voice's volume.
    pub fn control_directed(&mut self, id: u32, cmd: DirectedCmd) {
        if cmd == DirectedCmd::Stop {
            self.directed.retain(|v| v.id != id);
            return;
        }
        let Some(voice) = self.directed.iter_mut().find(|v| v.id == id) else {
            return;
        };
        match cmd {
            DirectedCmd::Start { .. } | DirectedCmd::Stop => {}
            DirectedCmd::Pause => voice.source.pause(),
            DirectedCmd::Resume => voice.source.resume(),
            DirectedCmd::Seek(frame) => {
                voice.source.seek(frame);
                voice.prime();
            }
            DirectedCmd::Loop(looping) => voice.source.set_looping(looping),
            DirectedCmd::Volume(volume) => voice.params.volume = clamp_unit(volume),
        }
    }

    /// Directed voices playing.
    pub fn active_directed(&self) -> usize {
        self.directed.len()
    }
    /// Current output sample rate in Hz.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    /// Changes the output rate, as when a restarted stream runs at a new device's rate. Voices carry on.
    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        let next = sample_rate.max(1);
        if self.sample_rate != next {
            self.sample_rate = next;
            for chain in &mut self.effects {
                chain.rebuild(next);
            }
        }
    }
    /// Replaces `bus`'s effect chain (clamped to `MAX_BUS_EFFECTS`; extra effects are ignored) and resets its state. Effects on Music and Sfx run before Master; Master runs on the final mix.
    pub fn set_effects(&mut self, bus: Bus, effects: &[Effect]) {
        self.effects[bus_index(bus)].set(effects, self.sample_rate);
    }
    /// `set_effects` that keeps the chain's state where it can: the same chain again changes nothing, and moving
    /// only filter cutoffs retunes those filters, keeping their history so a sweep does not click. Any other change
    /// resets the chain like `set_effects`. Backends apply a game's effects this way.
    pub fn update_effects(&mut self, bus: Bus, effects: &[Effect]) {
        self.effects[bus_index(bus)].update(effects, self.sample_rate);
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn swap_effects(&mut self, bus: Bus, chain: &mut BusEffects) {
        std::mem::swap(&mut self.effects[bus_index(bus)], chain);
    }
    /// The configured effect chain for `bus` (at most `MAX_BUS_EFFECTS`).
    pub fn effects(&self, bus: Bus) -> &[Effect] {
        self.effects[bus_index(bus)].specs()
    }
    pub fn play_one_shot(&mut self, sound: Arc<SoundData>, params: PlayParams) {
        self.play_one_shot_at(sound, params, 0.0);
    }
    /// Starts a one-shot at `start_frame` in the source sound (wrapping modulo length when looping, or skipping if a non-looping sound has already ended).
    pub fn play_one_shot_at(
        &mut self,
        sound: Arc<SoundData>,
        params: PlayParams,
        start_frame: f64,
    ) {
        let Some(pos) = resolve_start_frame(start_frame, sound.frames(), params.looping) else {
            return;
        };
        self.push_voice(Voice {
            music: false,
            sound,
            params,
            pos,
            started_at: 0,
            fade: None,
        });
    }
    /// Adds `voice` as the newest one-shot, first dropping the oldest when `MAX_VOICES` are playing.
    fn push_voice(&mut self, mut voice: Voice) {
        if self.voices.len() >= MAX_VOICES
            && let Some((oldest_idx, _)) = self
                .voices
                .iter()
                .enumerate()
                .min_by_key(|(_, v)| v.started_at)
        {
            self.voices.swap_remove(oldest_idx);
        }
        voice.started_at = self.next_voice_seq;
        self.next_voice_seq = self.next_voice_seq.wrapping_add(1);
        self.voices.push(voice);
    }
    pub fn play_music(&mut self, sound: Arc<SoundData>, volume: f32) {
        self.play_music_at(sound, volume, 0.0);
    }
    /// Starts looping music at `start_frame` (wrapping modulo the sound's frame count).
    pub fn play_music_at(&mut self, sound: Arc<SoundData>, volume: f32, start_frame: f64) {
        let params = PlayParams {
            bus: Bus::Music,
            volume: clamp_unit(volume),
            pan: 0.0,
            looping: true,
        };
        if self.score_fade.is_none() {
            self.score = None;
        }
        self.music = resolve_start_frame(start_frame, sound.frames(), true).map(|pos| Voice {
            music: true,
            sound,
            params,
            pos,
            started_at: 0,
            fade: None,
        });
        self.music_stream = None;
    }
    /// Starts looping music at `start_frame` and resumes an in-progress fade-in from `fade_gain` to full volume over `fade_remaining_seconds`.
    pub fn play_music_fading_at(
        &mut self,
        sound: Arc<SoundData>,
        volume: f32,
        start_frame: f64,
        fade_gain: f32,
        fade_remaining_seconds: f32,
    ) {
        self.play_music_at(sound, volume, start_frame);
        if let Some(fade) = Fade::up_from(fade_gain, fade_remaining_seconds, self.sample_rate)
            && let Some(m) = self.music.as_mut()
        {
            m.fade = Some(fade);
        }
    }
    pub fn start_score(&mut self, score: crate::score::ScorePlayer) {
        self.stop_music();
        self.score = Some(score);
    }

    pub fn score_event(&mut self, kind: &str, intensity: Option<f32>) {
        if self.score_fade.is_some() {
            return;
        }
        if let Some(score) = &mut self.score {
            if let Some(value) = intensity {
                score.set_intensity(value);
            }
            score.cue(kind);
        }
    }

    fn mix_score(&mut self, out: &mut [f32], volume: f32) {
        let Some(score) = &mut self.score else {
            return;
        };
        if self.score_fade.is_none() {
            score.mix(out, self.sample_rate, volume);
            return;
        }
        for frame in out.chunks_exact_mut(2) {
            let (gain, alive) = Fade::advance(&mut self.score_fade);
            score.mix(frame, self.sample_rate, volume * gain);
            if !alive {
                self.score = None;
                self.score_fade = None;
                break;
            }
        }
    }

    pub fn stop_music(&mut self) {
        // Outgoing tracks share the one-shot pools until their ramps finish.
        // Other sounds on Bus::Music must continue to play.
        self.voices.retain(|v| !v.music);
        self.streams.retain(|v| !v.music);
        self.score = None;
        self.score_fade = None;
        self.music = None;
        self.music_stream = None;
    }
    /// Starts `sound` as the music, fading it in over `seconds` while the music before it fades out over the same
    /// time (zero seconds switches at once, like `play_music`).
    pub fn crossfade_music(&mut self, sound: Arc<SoundData>, volume: f32, seconds: f32) {
        self.fade_music(seconds);
        self.play_music(sound, volume);
        if let Some(m) = self.music.as_mut().filter(|_| seconds > 0.0) {
            m.fade = Some(Fade::over(seconds, self.sample_rate, true));
        }
    }
    /// Fades the music out over `seconds` (stopping it at once for zero), then drops it. Streamed music fades
    /// among the streamed voices, so it counts against `MAX_STREAMS` while it fades.
    pub fn fade_music(&mut self, seconds: f32) {
        if seconds <= 0. || !seconds.is_finite() {
            return self.stop_music();
        }
        if let Some(score) = &mut self.score {
            score.cancel_pending();
            self.score_fade = Some(Fade::down_from(self.score_fade, seconds, self.sample_rate));
        }
        if let Some(mut old) = self.music.take() {
            old.fade = Some(Fade::down_from(old.fade, seconds, self.sample_rate));
            self.push_voice(old);
        }
        if let Some(mut old) = self.music_stream.take() {
            old.fade = Some(Fade::down_from(old.fade, seconds, self.sample_rate));
            self.push_stream(old);
        }
    }
    /// Fades every sound playing on `bus` (every sound for `Master`), the music included when it is on that bus,
    /// to silence over `seconds`, then drops them; zero seconds stops them at once. Sounds started later play as usual.
    pub fn fade_bus(&mut self, bus: Bus, seconds: f32) {
        if bus != Bus::Sfx {
            self.fade_music(seconds);
        }
        let rate = self.sample_rate;
        let on_bus = |p: &PlayParams| bus == Bus::Master || p.bus == bus;
        if seconds > 0.0 {
            for v in self.voices.iter_mut().filter(|v| on_bus(&v.params)) {
                v.fade = Some(Fade::down_from(v.fade, seconds, rate));
            }
            for v in self.streams.iter_mut().filter(|v| on_bus(&v.params)) {
                v.fade = Some(Fade::down_from(v.fade, seconds, rate));
            }
        } else {
            self.voices.retain(|v| !on_bus(&v.params));
            self.streams.retain(|v| !on_bus(&v.params));
        }
    }
    /// Stops every voice playing `sound` (the same decoded data), the music included.
    pub fn stop_sound(&mut self, sound: &Arc<SoundData>) {
        if let Some(score) = &mut self.score {
            score.fade_sound(sound, 0., self.sample_rate);
        }
        self.voices.retain(|v| !Arc::ptr_eq(&v.sound, sound));
        if self
            .music
            .as_ref()
            .is_some_and(|m| Arc::ptr_eq(&m.sound, sound))
        {
            self.music = None;
        }
    }
    /// Fades every voice playing `sound` (the same decoded data), the music included, to silence over `seconds`, then
    /// drops it; zero seconds stops it at once. Other sounds on the same bus, and the music when it is another track,
    /// are untouched.
    pub fn fade_sound(&mut self, sound: &Arc<SoundData>, seconds: f32) {
        if seconds <= 0.0 {
            return self.stop_sound(sound);
        }
        if let Some(score) = &mut self.score {
            score.fade_sound(sound, seconds, self.sample_rate);
        }
        if let Some(mut m) = self.music.take_if(|m| Arc::ptr_eq(&m.sound, sound)) {
            m.fade = Some(Fade::down_from(m.fade, seconds, self.sample_rate));
            self.push_voice(m);
        }
        let rate = self.sample_rate;
        for v in self
            .voices
            .iter_mut()
            .filter(|v| Arc::ptr_eq(&v.sound, sound))
        {
            v.fade = Some(Fade::down_from(v.fade, seconds, rate));
        }
    }
    /// Fades every streamed voice decoding `sound`, the streamed music included, like `fade_sound`.
    pub fn fade_stream(&mut self, sound: &Arc<StreamedSound>, seconds: f32) {
        if seconds <= 0.0 {
            return self.stop_stream(sound);
        }
        let ours = |v: &StreamVoice| Arc::ptr_eq(v.dec.sound(), sound);
        if let Some(m) = self.music_stream.take_if(|m| ours(m)) {
            self.push_stream(m);
        }
        let rate = self.sample_rate;
        for v in self.streams.iter_mut().filter(|v| ours(v)) {
            v.fade = Some(Fade::down_from(v.fade, seconds, rate));
        }
    }
    /// Stops every streamed voice decoding `sound` (the same compressed data), the streamed music included.
    pub fn stop_stream(&mut self, sound: &Arc<StreamedSound>) {
        let other = |v: &StreamVoice| !Arc::ptr_eq(v.dec.sound(), sound);
        self.streams.retain(other);
        if self.music_stream.as_ref().is_some_and(|m| !other(m)) {
            self.music_stream = None;
        }
    }
    pub fn set_volume(&mut self, bus: Bus, volume: f32) {
        self.volumes.set(bus, volume);
    }
    pub fn volume(&self, bus: Bus) -> f32 {
        self.volumes.get(bus)
    }
    pub fn active_voices(&self) -> usize {
        self.voices.len()
            + usize::from(self.music.is_some())
            + usize::from(self.score.is_some())
            + self.active_streams()
            + self.directed.len()
    }
    pub fn voice_capacity(&self) -> usize {
        self.voices.capacity()
    }
    pub fn render_stereo(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        if self.effects.iter().any(BusEffects::is_active) {
            return self.render_stereo_with_effects(out);
        }
        let (r, v) = (self.sample_rate, self.volumes);
        self.mix_score(out, v.effective(Bus::Music));
        if let Some(m) = &mut self.music {
            mix_voice(m, out, r, v);
        }
        if let Some(m) = &mut self.music_stream
            && !m.mix(out, r, v)
        {
            self.music_stream = None;
        }
        self.streams.retain_mut(|s| s.mix(out, r, v));
        self.directed.retain_mut(|d| d.mix(out, r, v));
        let mut i = 0;
        while i < self.voices.len() {
            if mix_voice(&mut self.voices[i], out, r, v) {
                i += 1;
            } else {
                self.voices.swap_remove(i);
            }
        }
        out.iter_mut().for_each(|s| *s = s.clamp(-1.0, 1.0));
    }

    fn render_stereo_with_effects(&mut self, out: &mut [f32]) {
        let (r, master_gain) = (self.sample_rate, clamp_unit(self.volumes.master));
        let (music_gain, sfx_gain) = (clamp_unit(self.volumes.music), clamp_unit(self.volumes.sfx));
        let unit_vols = BusVolumes::default();
        let stereo_len = out.len() & !1;
        for chunk in out[..stereo_len].chunks_mut(MIX_CHUNK_SAMPLES) {
            let n = chunk.len();
            let (mut music, mut sfx) = ([0.0f32; MIX_CHUNK_SAMPLES], [0.0f32; MIX_CHUNK_SAMPLES]);
            let (mb, sb) = (&mut music[..n], &mut sfx[..n]);
            self.mix_score(mb, 1.);
            if let Some(m) = &mut self.music {
                mix_voice(m, mb, r, unit_vols);
            }
            if let Some(m) = &mut self.music_stream
                && !m.mix(mb, r, unit_vols)
            {
                self.music_stream = None;
            }
            self.streams
                .retain_mut(|s| s.mix(bus_buf(s.params.bus, chunk, mb, sb), r, unit_vols));
            self.directed
                .retain_mut(|d| d.mix(bus_buf(d.params.bus, chunk, mb, sb), r, unit_vols));
            let mut i = 0;
            while i < self.voices.len() {
                let dst = bus_buf(self.voices[i].params.bus, chunk, mb, sb);
                if mix_voice(&mut self.voices[i], dst, r, unit_vols) {
                    i += 1;
                } else {
                    self.voices.swap_remove(i);
                }
            }
            self.effects[bus_index(Bus::Music)].process_stereo(mb);
            self.effects[bus_index(Bus::Sfx)].process_stereo(sb);
            for i in 0..n {
                chunk[i] += mb[i] * music_gain + sb[i] * sfx_gain;
            }
            self.effects[bus_index(Bus::Master)].process_stereo(chunk);
            for s in chunk.iter_mut() {
                *s = clamp_finite(*s * master_gain, -1.0, 1.0);
            }
        }
    }
}

fn resolve_start_frame(start_frame: f64, frames: usize, looping: bool) -> Option<f64> {
    if frames == 0 {
        return None;
    }
    if start_frame.is_infinite() && start_frame.is_sign_positive() {
        return looping.then_some(0.0);
    }
    let pos = if start_frame.is_finite() && start_frame > 0.0 {
        start_frame
    } else {
        0.0
    };
    let len = frames as f64;
    if looping {
        Some(pos % len)
    } else if pos < len {
        Some(pos)
    } else {
        None
    }
}

fn bus_buf<'a>(
    bus: Bus,
    master: &'a mut [f32],
    music: &'a mut [f32],
    sfx: &'a mut [f32],
) -> &'a mut [f32] {
    match bus {
        Bus::Master => master,
        Bus::Music => music,
        Bus::Sfx => sfx,
    }
}

/// Renders `mixer` into separate left and right buffers, as Web Audio's script processor wants them, through the
/// interleaved `scratch` (grown only when a longer block than before is asked for). Renders the shorter length.
pub fn render_planar(
    mixer: &mut Mixer,
    scratch: &mut Vec<f32>,
    left: &mut [f32],
    right: &mut [f32],
) {
    let frames = left.len().min(right.len());
    if scratch.len() < frames * 2 {
        scratch.resize(frames * 2, 0.0);
    }
    let stereo = &mut scratch[..frames * 2];
    mixer.render_stereo(stereo);
    for (i, lr) in stereo.chunks_exact(2).enumerate() {
        left[i] = lr[0];
        right[i] = lr[1];
    }
}
