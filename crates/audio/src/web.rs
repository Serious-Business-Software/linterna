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

/// Web Audio backend with bus gain nodes and stereo panning.
pub struct WebBackend {
    ctx: AudioContext,
    master: GainNode,
    music: GainNode,
    sfx: GainNode,
    volumes: BusVolumes,
    buffers: HashMap<String, AudioBuffer>,
    music_src: Option<AudioBufferSourceNode>,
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
        {
            let _ = src.start();
        }
    }

    fn play_music(&mut self, name: &str, sound: &Arc<SoundData>, volume: f32) {
        self.stop_music();
        let Some(buf) = self.buffer_for(name, sound) else {
            return;
        };
        let (Ok(src), Ok(gain)) = (self.ctx.create_buffer_source(), self.ctx.create_gain()) else {
            return;
        };
        src.set_buffer(Some(&buf));
        src.set_loop(true);
        gain.gain().set_value(clamp_finite(volume, 0.0, 1.0));
        if src.connect_with_audio_node(&gain).is_ok()
            && gain.connect_with_audio_node(&self.music).is_ok()
            && src.start().is_ok()
        {
            self.music_src = Some(src);
        }
    }

    fn stop_music(&mut self) {
        if let Some(src) = self.music_src.take() {
            let sched: &AudioScheduledSourceNode = src.as_ref();
            let _ = sched.stop();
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
