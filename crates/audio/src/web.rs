//! Browser Web Audio playback backend built on `web-sys`.

use crate::backend::AudioBackend;
use crate::mixer::{Bus, BusVolumes, PlayParams};
use crate::sound::{AudioError, SoundData, clamp_finite};
use std::collections::HashMap;
use std::sync::Arc;
use wasm_bindgen::JsValue;
use web_sys::{
    AudioBuffer, AudioBufferSourceNode, AudioContext, AudioContextState, AudioScheduledSourceNode,
    GainNode,
};

fn js_err(err: JsValue) -> AudioError {
    AudioError::Device(format!("Web Audio error: {err:?}"))
}

/// A playing source and its own gain, so it can be stopped or faded.
struct Playing {
    name: String,
    bus: Bus,
    src: AudioBufferSourceNode,
    gain: GainNode,
    /// The context time it ends at (infinite while looping).
    ends: f64,
}

impl Playing {
    /// Ramps the gain to silence over `seconds` from now and stops the source then.
    fn fade_out(&self, now: f64, seconds: f32) {
        let end = now + f64::from(seconds.max(0.0));
        let param = self.gain.gain();
        let _ = param.cancel_scheduled_values(now);
        let _ = param.set_value_at_time(param.value(), now);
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
    buffers: HashMap<String, AudioBuffer>,
    music_src: Option<Playing>,
    /// One-shots that may still be playing, pruned as they end.
    playing: Vec<Playing>,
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
            buffers: HashMap::new(),
            music_src: None,
            playing: Vec::new(),
        })
    }

    /// Returns the underlying `AudioContext` so the host can call `resume()` inside a DOM gesture.
    pub fn context(&self) -> &AudioContext {
        &self.ctx
    }

    fn buffer_for(&mut self, name: &str, sound: &SoundData) -> Option<AudioBuffer> {
        if let Some(buf) = self.buffers.get(name) {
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
        self.buffers.insert(name.to_string(), buf.clone());
        Some(buf)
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
    fn play_one_shot(&mut self, name: &str, sound: &Arc<SoundData>, params: PlayParams) {
        if !crate::backend::web_allows_one_shot(self.ctx.state() == AudioContextState::Running) {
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
            let (name, bus) = (name.to_string(), params.bus);
            self.playing.push(Playing {
                name,
                bus,
                src,
                gain,
                ends,
            });
        }
    }

    fn play_music(&mut self, name: &str, sound: &Arc<SoundData>, volume: f32) {
        self.crossfade_music(name, sound, volume, 0.0);
    }

    fn stop_music(&mut self) {
        if let Some(old) = self.music_src.take() {
            old.fade_out(self.ctx.current_time(), 0.0);
        }
    }

    fn crossfade_music(&mut self, name: &str, sound: &Arc<SoundData>, volume: f32, seconds: f32) {
        let now = self.ctx.current_time();
        if let Some(old) = self.music_src.take() {
            old.fade_out(now, seconds);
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
            let (name, bus, ends) = (name.to_string(), Bus::Music, f64::INFINITY);
            self.music_src = Some(Playing {
                name,
                bus,
                src,
                gain,
                ends,
            });
        }
    }

    fn stop_sound(&mut self, name: &str, _sound: &Arc<SoundData>) {
        let now = self.ctx.current_time();
        self.playing.retain(|p| {
            let stop = p.name == name && p.ends > now;
            if stop {
                p.fade_out(now, 0.0);
            }
            !stop && p.ends > now
        });
        if self.music_src.as_ref().is_some_and(|m| m.name == name) {
            self.stop_music();
        }
    }

    fn fade_bus(&mut self, bus: Bus, seconds: f32) {
        let now = self.ctx.current_time();
        self.playing.retain(|p| {
            let fade = (bus == Bus::Master || p.bus == bus) && p.ends > now;
            if fade {
                p.fade_out(now, seconds);
            }
            !fade && p.ends > now
        });
        if bus != Bus::Sfx
            && let Some(old) = self.music_src.take()
        {
            old.fade_out(now, seconds);
        }
    }

    fn set_volume(&mut self, bus: Bus, volume: f32) {
        self.volumes.set(bus, volume);
        self.bus_node(bus).gain().set_value(self.volumes.get(bus));
    }

    fn volume(&self, bus: Bus) -> f32 {
        self.volumes.get(bus)
    }

    fn unlock(&mut self) {
        if self.ctx.state() == AudioContextState::Suspended {
            let _ = self.ctx.resume();
        }
    }
}
