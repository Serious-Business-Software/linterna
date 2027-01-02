//! Browser Web Audio playback backend built on `web-sys`.

use crate::backend::{AudioBackend, DirectedCmd};
use crate::effects::{BusEffectSpecs, Effect};
use crate::mixer::{Bus, BusVolumes, Mixer, PlayParams, render_planar};
use crate::sound::{AudioError, SoundData, clamp_finite};
use crate::stream::{PcmSource, StreamedSound};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{
    AudioBuffer, AudioBufferSourceNode, AudioContext, AudioContextState, AudioProcessingEvent,
    AudioScheduledSourceNode, GainNode, ScriptProcessorNode,
};

/// Frames per script processor callback: about 85 ms at 48 kHz, long enough that a busy frame does not starve it.
const STREAM_BLOCK: u32 = 4096;

/// Streamed sounds and sounds under bus effects play through a `Mixer` that a script processor node pulls from, decoding a packet at a time on the page's thread. The node feeds the destination directly, so the mixer applies master, music and effects volumes and chains identically to desktop.
struct Streams {
    mixer: Rc<RefCell<Mixer>>,
    _node: ScriptProcessorNode,
    _on_process: Closure<dyn FnMut(AudioProcessingEvent)>,
}

impl Streams {
    fn new(
        ctx: &AudioContext,
        volumes: BusVolumes,
        effects: &BusEffectSpecs,
    ) -> Result<Streams, JsValue> {
        let mut mixer = Mixer::new(ctx.sample_rate() as u32);
        for bus in [Bus::Master, Bus::Music, Bus::Sfx] {
            mixer.set_volume(bus, volumes.get(bus));
            mixer.set_effects(bus, effects.get(bus));
        }
        let mixer = Rc::new(RefCell::new(mixer));
        let node = ctx
            .create_script_processor_with_buffer_size_and_number_of_input_channels_and_number_of_output_channels(
                STREAM_BLOCK, 0, 2,
            )?;
        let shared = Rc::clone(&mixer);
        let (mut scratch, mut left, mut right) = (Vec::new(), Vec::new(), Vec::new());
        let on_process =
            Closure::<dyn FnMut(AudioProcessingEvent)>::new(move |e: AudioProcessingEvent| {
                let Ok(out) = e.output_buffer() else { return };
                let frames = out.length() as usize;
                left.resize(frames, 0.0);
                right.resize(frames, 0.0);
                if let Ok(mut m) = shared.try_borrow_mut() {
                    render_planar(&mut m, &mut scratch, &mut left, &mut right);
                } else {
                    left.fill(0.0);
                    right.fill(0.0);
                }
                let _ = out.copy_to_channel(&left, 0);
                let _ = out.copy_to_channel(&right, 1);
            });
        node.set_onaudioprocess(Some(on_process.as_ref().unchecked_ref()));
        node.connect_with_audio_node(&ctx.destination())?;
        Ok(Streams {
            mixer,
            _node: node,
            _on_process: on_process,
        })
    }
}

fn js_err(err: JsValue) -> AudioError {
    AudioError::Device(format!("Web Audio error: {err:?}"))
}

fn finite_fade_seconds(seconds: f32) -> f32 {
    if seconds.is_finite() && seconds > 0.0 {
        seconds
    } else {
        0.0
    }
}

/// A playing source and its own gain, so it can be stopped, faded, or migrated into `Streams` when effects turn on.
struct Playing {
    name: String,
    sound: Arc<SoundData>,
    params: PlayParams,
    src: AudioBufferSourceNode,
    gain: GainNode,
    started_at: f64,
    fade_in_ends: f64,
    /// The context time it ends at (infinite while looping).
    ends: f64,
}

impl Playing {
    /// Ramps the gain to silence over `seconds` from now and stops the source then.
    fn fade_out(&self, now: f64, seconds: f32) {
        let end = now + f64::from(finite_fade_seconds(seconds));
        let param = self.gain.gain();
        // Cancelling a future ramp endpoint can reset the value to its start.
        let level = param.value();
        let _ = param.cancel_scheduled_values(now);
        let _ = param.set_value_at_time(level, now);
        let _ = param.linear_ramp_to_value_at_time(0.0, end);
        let sched: &AudioScheduledSourceNode = self.src.as_ref();
        let _ = sched.stop_with_when(end);
    }
}

/// Web Audio backend with bus gain nodes and stereo panning.
pub struct WebBackend {
    ctx: AudioContext,
    master: GainNode,
    music: GainNode,
    sfx: GainNode,
    volumes: BusVolumes,
    effects: BusEffectSpecs,
    buffers: HashMap<String, (std::sync::Weak<SoundData>, AudioBuffer)>,
    music_src: Option<Playing>,
    // Web Audio keeps scheduled sources alive after Rust drops their handles.
    outgoing: Vec<Playing>,
    /// One-shots that may still be playing, pruned as they end.
    playing: Vec<Playing>,
    streams: Option<Streams>,
}

impl WebBackend {
    pub fn try_new() -> Result<WebBackend, AudioError> {
        let ctx = AudioContext::new().map_err(js_err)?;
        let master = ctx.create_gain().map_err(js_err)?;
        let music = ctx.create_gain().map_err(js_err)?;
        let sfx = ctx.create_gain().map_err(js_err)?;
        music.connect_with_audio_node(&master).map_err(js_err)?;
        sfx.connect_with_audio_node(&master).map_err(js_err)?;
        master
            .connect_with_audio_node(&ctx.destination())
            .map_err(js_err)?;
        Ok(WebBackend {
            ctx,
            master,
            music,
            sfx,
            volumes: BusVolumes::default(),
            effects: BusEffectSpecs::default(),
            buffers: HashMap::new(),
            music_src: None,
            outgoing: Vec::new(),
            playing: Vec::new(),
            streams: None,
        })
    }

    /// Returns the underlying `AudioContext` so the host can call `resume()` inside a DOM gesture.
    pub fn context(&self) -> &AudioContext {
        &self.ctx
    }

    fn buffer_for(&mut self, name: &str, sound: &Arc<SoundData>) -> Option<AudioBuffer> {
        if let Some((source, buf)) = self.buffers.get(name)
            && source.ptr_eq(&Arc::downgrade(sound))
        {
            return Some(buf.clone());
        }
        let frames = sound.frames();
        if frames == 0 || sound.channels == 0 {
            return None;
        }
        let ch = u32::from(sound.channels);
        let buf = self
            .ctx
            .create_buffer(ch, frames as u32, sound.sample_rate as f32)
            .ok()?;
        let mut channel_data = vec![0.0f32; frames];
        for c in 0..usize::from(sound.channels) {
            let stride = usize::from(sound.channels);
            for (f, out) in channel_data.iter_mut().enumerate() {
                *out = sound.samples[f * stride + c];
            }
            let _ = buf.copy_to_channel(&channel_data, c as i32);
        }
        self.buffers
            .insert(name.to_string(), (Arc::downgrade(sound), buf.clone()));
        Some(buf)
    }

    /// The streaming mixer, made on first use so a game without streamed sounds runs no script processor.
    fn stream_mixer(&mut self) -> Option<Rc<RefCell<Mixer>>> {
        if self.streams.is_none() {
            self.streams = Streams::new(&self.ctx, self.volumes, &self.effects).ok();
        }
        self.streams.as_ref().map(|s| Rc::clone(&s.mixer))
    }

    fn migrate_to_mixer(&mut self, bus: Bus) {
        let now = self.ctx.current_time();
        let needs_music = bus != Bus::Sfx && self.music_src.is_some();
        let needs_playing = self
            .playing
            .iter()
            .any(|p| p.ends > now && (bus == Bus::Master || p.params.bus == bus));
        if !needs_music && !needs_playing {
            return;
        }
        let Some(mixer) = self.stream_mixer() else {
            return;
        };
        let mut m = mixer.borrow_mut();
        if bus != Bus::Sfx
            && let Some(music) = self.music_src.take()
        {
            music.fade_out(now, 0.0);
            if let Some(frame) = crate::backend::web_migration_frame(
                now - music.started_at,
                music.sound.sample_rate,
                music.sound.frames(),
                true,
            ) {
                let remaining = (music.fade_in_ends - now).max(0.0) as f32;
                let progress = if music.fade_in_ends > music.started_at {
                    ((now - music.started_at) / (music.fade_in_ends - music.started_at))
                        .clamp(0.0, 1.0) as f32
                } else {
                    1.0
                };
                if remaining > 0.0 && progress < 1.0 {
                    m.play_music_fading_at(
                        music.sound,
                        music.params.volume,
                        frame,
                        progress,
                        remaining,
                    );
                } else {
                    m.play_music_at(music.sound, music.params.volume, frame);
                }
            }
        }
        let mut keep = Vec::with_capacity(self.playing.len());
        for p in self.playing.drain(..) {
            if p.ends <= now {
                continue;
            }
            if bus == Bus::Master || p.params.bus == bus {
                p.fade_out(now, 0.0);
                if let Some(frame) = crate::backend::web_migration_frame(
                    now - p.started_at,
                    p.sound.sample_rate,
                    p.sound.frames(),
                    p.params.looping,
                ) {
                    m.play_one_shot_at(p.sound, p.params, frame);
                }
            } else {
                keep.push(p);
            }
        }
        self.playing = keep;
    }

    /// Keep fading tracks reachable for a later stop. A second fade may
    /// shorten an existing ramp but should never extend its lifetime.
    fn fade_tracks(&mut self, name: Option<&str>, seconds: f32) {
        let now = self.ctx.current_time();
        let end = now + f64::from(seconds);
        let matches = |p: &Playing| name.is_none_or(|n| p.name == n);
        self.outgoing.retain_mut(|p| {
            if p.ends <= now {
                return false;
            }
            if matches(p) && end < p.ends {
                p.fade_out(now, seconds);
                p.ends = end;
            }
            p.ends > now
        });
        if let Some(mut old) = self.music_src.take_if(|p| matches(p)) {
            old.fade_out(now, seconds);
            if seconds > 0. {
                old.ends = end;
                if self.outgoing.len() == crate::MAX_VOICES {
                    self.outgoing.remove(0).fade_out(now, 0.);
                }
                self.outgoing.push(old);
            }
        }
    }

    fn bus_node(&self, bus: Bus) -> &GainNode {
        match bus {
            Bus::Master => &self.master,
            Bus::Music => &self.music,
            Bus::Sfx => &self.sfx,
        }
    }
}

impl AudioBackend for WebBackend {
    fn start_score(&mut self, score: crate::score::ScorePlayer) -> bool {
        let Some(m) = self.stream_mixer() else {
            return false;
        };
        self.stop_music();
        m.borrow_mut().start_score(score);
        true
    }
    fn score_event(&mut self, kind: &str, intensity: Option<f32>) {
        if let Some(s) = &self.streams {
            s.mixer.borrow_mut().score_event(kind, intensity);
        }
    }

    fn play_one_shot(&mut self, name: &str, sound: &Arc<SoundData>, params: PlayParams) {
        if !crate::backend::web_allows_one_shot(self.ctx.state() == AudioContextState::Running) {
            return;
        }
        if self.effects.any_active_for(params.bus) {
            if let Some(m) = self.stream_mixer() {
                m.borrow_mut().play_one_shot(Arc::clone(sound), params);
            }
            return;
        }
        let Some(buf) = self.buffer_for(name, sound) else {
            return;
        };
        let (Ok(src), Ok(gain), Ok(panner)) = (
            self.ctx.create_buffer_source(),
            self.ctx.create_gain(),
            self.ctx.create_stereo_panner(),
        ) else {
            return;
        };
        src.set_buffer(Some(&buf));
        src.set_loop(params.looping);
        gain.gain().set_value(clamp_finite(params.volume, 0.0, 1.0));
        panner.pan().set_value(clamp_finite(params.pan, -1.0, 1.0));
        if src.connect_with_audio_node(&gain).is_ok()
            && gain.connect_with_audio_node(&panner).is_ok()
            && panner
                .connect_with_audio_node(self.bus_node(params.bus))
                .is_ok()
            && src.start().is_ok()
        {
            let now = self.ctx.current_time();
            self.playing.retain(|p| p.ends > now);
            let ends = if params.looping {
                f64::INFINITY
            } else {
                now + buf.duration()
            };
            self.playing.push(Playing {
                name: name.to_string(),
                sound: Arc::clone(sound),
                params,
                src,
                gain,
                started_at: now,
                fade_in_ends: now,
                ends,
            });
        }
    }

    fn play_music(&mut self, name: &str, sound: &Arc<SoundData>, volume: f32) {
        self.crossfade_music(name, sound, volume, 0.0);
    }

    fn stop_music(&mut self) {
        self.fade_tracks(None, 0.);
        if let Some(s) = &self.streams {
            s.mixer.borrow_mut().stop_music();
        }
    }

    fn crossfade_music(&mut self, name: &str, sound: &Arc<SoundData>, volume: f32, seconds: f32) {
        let seconds = finite_fade_seconds(seconds);
        let now = self.ctx.current_time();
        self.fade_tracks(None, seconds);
        // If the software mixer is unavailable, let native Web Audio
        // crossfade the fallback track even when effects were requested.
        if self.effects.any_active_for(Bus::Music)
            && let Some(m) = self.stream_mixer()
        {
            m.borrow_mut()
                .crossfade_music(Arc::clone(sound), volume, seconds);
            return;
        }
        if let Some(s) = &self.streams {
            s.mixer.borrow_mut().fade_music(seconds);
        }
        let Some(buf) = self.buffer_for(name, sound) else {
            return;
        };
        let (Ok(src), Ok(gain)) = (self.ctx.create_buffer_source(), self.ctx.create_gain()) else {
            return;
        };
        src.set_buffer(Some(&buf));
        src.set_loop(true);
        let volume = clamp_finite(volume, 0.0, 1.0);
        if seconds > 0.0 {
            let _ = gain.gain().set_value_at_time(0.0, now);
            let _ = gain
                .gain()
                .linear_ramp_to_value_at_time(volume, now + f64::from(seconds));
        } else {
            gain.gain().set_value(volume);
        }
        if src.connect_with_audio_node(&gain).is_ok()
            && gain.connect_with_audio_node(&self.music).is_ok()
            && src.start().is_ok()
        {
            let fade_in_ends = now + f64::from(seconds);
            self.music_src = Some(Playing {
                name: name.to_string(),
                sound: Arc::clone(sound),
                params: PlayParams {
                    bus: Bus::Music,
                    volume,
                    pan: 0.0,
                    looping: true,
                },
                src,
                gain,
                started_at: now,
                fade_in_ends,
                ends: f64::INFINITY,
            });
        }
    }

    fn stop_sound(&mut self, name: &str, sound: &Arc<SoundData>) {
        self.fade_sound(name, sound, 0.0);
    }

    fn fade_sound(&mut self, name: &str, sound: &Arc<SoundData>, seconds: f32) {
        let seconds = finite_fade_seconds(seconds);
        let now = self.ctx.current_time();
        self.playing.retain(|p| {
            let stop = p.name == name && p.ends > now;
            if stop {
                p.fade_out(now, seconds);
            }
            !stop && p.ends > now
        });
        self.fade_tracks(Some(name), seconds);
        if let Some(s) = &self.streams {
            s.mixer.borrow_mut().fade_sound(sound, seconds);
        }
    }

    fn fade_bus(&mut self, bus: Bus, seconds: f32) {
        let seconds = finite_fade_seconds(seconds);
        let now = self.ctx.current_time();
        self.playing.retain(|p| {
            let fade = (bus == Bus::Master || p.params.bus == bus) && p.ends > now;
            if fade {
                p.fade_out(now, seconds);
            }
            !fade && p.ends > now
        });
        if bus != Bus::Sfx {
            self.fade_tracks(None, seconds);
        }
        if let Some(s) = &self.streams {
            s.mixer.borrow_mut().fade_bus(bus, seconds);
        }
    }

    fn set_volume(&mut self, bus: Bus, volume: f32) {
        self.volumes.set(bus, volume);
        self.bus_node(bus).gain().set_value(self.volumes.get(bus));
        if let Some(s) = &self.streams {
            s.mixer.borrow_mut().set_volume(bus, self.volumes.get(bus));
        }
    }

    fn play_stream(&mut self, _name: &str, sound: &Arc<StreamedSound>, params: PlayParams) {
        if !crate::backend::web_allows_one_shot(self.ctx.state() == AudioContextState::Running) {
            return;
        }
        if let (Ok(dec), Some(m)) = (sound.decoder(params.looping), self.stream_mixer()) {
            m.borrow_mut().play_stream(dec, params);
        }
    }

    fn play_music_stream(&mut self, _name: &str, sound: &Arc<StreamedSound>, volume: f32) {
        self.stop_music();
        if let (Ok(dec), Some(m)) = (sound.decoder(true), self.stream_mixer()) {
            m.borrow_mut().play_music_stream(dec, volume);
        }
    }

    fn stop_stream(&mut self, _name: &str, sound: &Arc<StreamedSound>) {
        if let Some(s) = &self.streams {
            s.mixer.borrow_mut().stop_stream(sound);
        }
    }

    fn fade_stream(&mut self, _name: &str, sound: &Arc<StreamedSound>, seconds: f32) {
        if let Some(s) = &self.streams {
            s.mixer.borrow_mut().fade_stream(sound, seconds);
        }
    }

    fn crossfade_music_stream(
        &mut self,
        _name: &str,
        sound: &Arc<StreamedSound>,
        volume: f32,
        seconds: f32,
    ) {
        let seconds = finite_fade_seconds(seconds);
        self.fade_tracks(None, seconds);
        if let (Ok(dec), Some(m)) = (sound.decoder(true), self.stream_mixer()) {
            m.borrow_mut().crossfade_music_stream(dec, volume, seconds);
        }
    }

    fn volume(&self, bus: Bus) -> f32 {
        self.volumes.get(bus)
    }

    fn play_directed(&mut self, id: u32, source: PcmSource, params: PlayParams) {
        if let Some(m) = self.stream_mixer() {
            m.borrow_mut().play_directed(id, source, params);
        }
    }

    fn control_directed(&mut self, id: u32, cmd: DirectedCmd) {
        if let Some(s) = &self.streams {
            s.mixer.borrow_mut().control_directed(id, cmd);
        }
    }

    fn set_effects(&mut self, bus: Bus, effects: &[Effect]) {
        self.effects.set(bus, effects);
        if let Some(s) = &self.streams {
            s.mixer
                .borrow_mut()
                .update_effects(bus, self.effects.get(bus));
        }
        if self.effects.has_active(bus) {
            self.migrate_to_mixer(bus);
        }
    }

    fn effects(&self, bus: Bus) -> &[Effect] {
        self.effects.get(bus)
    }

    fn unlock(&mut self) {
        if self.ctx.state() == AudioContextState::Suspended {
            let _ = self.ctx.resume();
        }
    }
}
