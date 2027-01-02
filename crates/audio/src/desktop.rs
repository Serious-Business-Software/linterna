//! Desktop audio output backend powered by `cpal` and the pure-Rust `Mixer`.

use crate::backend::{AudioBackend, DirectedCmd};
use crate::effects::{BusEffectSpecs, BusEffects, Effect};
use crate::mixer::{Bus, BusVolumes, Mixer, PlayParams};
use crate::sound::{AudioError, SoundData};
use crate::stream::{PcmSource, StreamedSound};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{Arc, Mutex};

/// Computes the stereo scratch buffer length (in f32 samples) once from `config` so the audio
/// callback never reallocates on the real-time thread.
pub fn scratch_len_for_config(config: &cpal::StreamConfig) -> usize {
    let frames = match config.buffer_size {
        cpal::BufferSize::Fixed(n) => (n as usize).max(1),
        cpal::BufferSize::Default => (config.sample_rate as usize / 20).clamp(1024, 4096),
    };
    frames * 2
}

/// Renders `mixer` into `data` (`channels` interleaved samples per frame) using fixed-size
/// `scratch`. Large callbacks are rendered in chunks so `scratch` never grows on the audio thread.
pub fn render_callback_buffer<T: cpal::SizedSample + cpal::FromSample<f32>>(
    mixer: &Mutex<Mixer>,
    scratch: &mut [f32],
    channels: usize,
    data: &mut [T],
) {
    let channels = channels.max(1);
    let max_frames = scratch.len() / 2;
    if max_frames == 0 {
        for sample in data.iter_mut() {
            *sample = T::from_sample(0.0);
        }
        return;
    }
    let mut guard = mixer.try_lock().ok();
    for out_chunk in data.chunks_mut(max_frames * channels) {
        let frames = out_chunk.len() / channels;
        let stereo = &mut scratch[..frames * 2];
        if let Some(m) = guard.as_deref_mut() {
            m.render_stereo(stereo);
        } else {
            stereo.fill(0.0);
        }
        for (frame_idx, out_frame) in out_chunk.chunks_exact_mut(channels).enumerate() {
            let (l, r) = (stereo[frame_idx * 2], stereo[frame_idx * 2 + 1]);
            if channels == 1 {
                out_frame[0] = T::from_sample((l + r) * 0.5);
            } else {
                out_frame[0] = T::from_sample(l);
                out_frame[1] = T::from_sample(r);
                for extra in &mut out_frame[2..] {
                    *extra = T::from_sample(0.0);
                }
            }
        }
    }
}

fn build_stream<T: cpal::SizedSample + cpal::FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mixer: Arc<Mutex<Mixer>>,
) -> Result<cpal::Stream, AudioError> {
    let channels = usize::from(config.channels).max(1);
    let mut scratch = vec![0.0f32; scratch_len_for_config(&config)];
    let stream = device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                render_callback_buffer(&mixer, &mut scratch, channels, data);
            },
            |err| eprintln!("audio stream error: {err}"),
            None,
        )
        .map_err(|e| AudioError::Device(format!("cannot open audio stream: {e}")))?;
    stream
        .play()
        .map_err(|e| AudioError::Device(format!("cannot start audio stream: {e}")))?;
    Ok(stream)
}

/// Opens the default output device's stream, rendering `mixer` at the device's rate.
fn open_stream(mixer: &Arc<Mutex<Mixer>>) -> Result<cpal::Stream, AudioError> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| AudioError::Device("no default audio output device".into()))?;
    let supported = device
        .default_output_config()
        .map_err(|e| AudioError::Device(format!("cannot query output config: {e}")))?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    if let Ok(mut m) = mixer.lock() {
        m.set_sample_rate(config.sample_rate);
    }
    let mixer = Arc::clone(mixer);
    match format {
        cpal::SampleFormat::F32 => build_stream::<f32>(&device, config, mixer),
        cpal::SampleFormat::I16 => build_stream::<i16>(&device, config, mixer),
        cpal::SampleFormat::U16 => build_stream::<u16>(&device, config, mixer),
        other => Err(AudioError::Device(format!(
            "unsupported audio sample format {other:?}"
        ))),
    }
}

/// Real-time desktop playback backend using the system default output device.
pub struct DesktopBackend {
    mixer: Arc<Mutex<Mixer>>,
    volumes: BusVolumes,
    effects: BusEffectSpecs,
    stream: Option<cpal::Stream>,
}

impl DesktopBackend {
    pub fn try_new() -> Result<DesktopBackend, AudioError> {
        if crate::devices_disabled() {
            return Err(AudioError::Device(
                "audio devices disabled by LINTERNA_NO_DEVICES".into(),
            ));
        }
        let mixer = Arc::new(Mutex::new(Mixer::new(48_000)));
        let stream = Some(open_stream(&mixer)?);
        Ok(DesktopBackend {
            mixer,
            volumes: BusVolumes::default(),
            effects: BusEffectSpecs::default(),
            stream,
        })
    }

    fn with_mixer(&self, f: impl FnOnce(&mut Mixer)) {
        if let Ok(mut m) = self.mixer.lock() {
            f(&mut m);
        }
    }
}

impl AudioBackend for DesktopBackend {
    fn start_score(&mut self, score: crate::score::ScorePlayer) -> bool {
        let Ok(mut mixer) = self.mixer.lock() else {
            return false;
        };
        mixer.start_score(score);
        true
    }
    fn score_event(&mut self, kind: &str, intensity: Option<f32>) {
        self.with_mixer(|m| m.score_event(kind, intensity));
    }

    fn play_one_shot(&mut self, _name: &str, sound: &Arc<SoundData>, params: PlayParams) {
        self.with_mixer(|m| m.play_one_shot(Arc::clone(sound), params));
    }
    fn play_music(&mut self, _name: &str, sound: &Arc<SoundData>, volume: f32) {
        self.with_mixer(|m| m.play_music(Arc::clone(sound), volume));
    }
    fn stop_music(&mut self) {
        self.with_mixer(Mixer::stop_music);
    }
    fn set_volume(&mut self, bus: Bus, volume: f32) {
        self.volumes.set(bus, volume);
        let v = self.volumes.get(bus);
        self.with_mixer(|m| m.set_volume(bus, v));
    }
    fn volume(&self, bus: Bus) -> f32 {
        self.volumes.get(bus)
    }
    fn set_effects(&mut self, bus: Bus, effects: &[Effect]) {
        let in_place = crate::effects::updates_in_place(self.effects.get(bus), effects);
        self.effects.set(bus, effects);
        let kept = self.effects.get(bus);
        if in_place {
            // The same chain, or new filter cutoffs: retuned under the lock without allocating, keeping state.
            self.with_mixer(|m| m.update_effects(bus, kept));
            return;
        }
        // Allocate new delay lines and drop the replaced ones outside the real-time mixer mutex.
        let rate = self.mixer.lock().map_or(48_000, |m| m.sample_rate());
        let mut next = BusEffects::from_slice(kept, rate);
        self.with_mixer(|m| {
            if m.sample_rate() == rate {
                m.swap_effects(bus, &mut next);
            } else {
                m.set_effects(bus, kept);
            }
        });
        drop(next);
    }
    fn effects(&self, bus: Bus) -> &[Effect] {
        self.effects.get(bus)
    }
    fn stop_sound(&mut self, _name: &str, sound: &Arc<SoundData>) {
        self.with_mixer(|m| m.stop_sound(sound));
    }
    fn fade_bus(&mut self, bus: Bus, seconds: f32) {
        self.with_mixer(|m| m.fade_bus(bus, seconds));
    }
    fn fade_sound(&mut self, _name: &str, sound: &Arc<SoundData>, seconds: f32) {
        self.with_mixer(|m| m.fade_sound(sound, seconds));
    }
    fn fade_stream(&mut self, _name: &str, sound: &Arc<StreamedSound>, seconds: f32) {
        self.with_mixer(|m| m.fade_stream(sound, seconds));
    }
    fn crossfade_music(&mut self, _name: &str, sound: &Arc<SoundData>, volume: f32, seconds: f32) {
        self.with_mixer(|m| m.crossfade_music(Arc::clone(sound), volume, seconds));
    }
    fn play_stream(&mut self, _name: &str, sound: &Arc<StreamedSound>, params: PlayParams) {
        if let Ok(dec) = sound.decoder(params.looping) {
            self.with_mixer(|m| m.play_stream(dec, params));
        }
    }
    fn play_music_stream(&mut self, _name: &str, sound: &Arc<StreamedSound>, volume: f32) {
        if let Ok(dec) = sound.decoder(true) {
            self.with_mixer(|m| m.play_music_stream(dec, volume));
        }
    }
    fn stop_stream(&mut self, _name: &str, sound: &Arc<StreamedSound>) {
        self.with_mixer(|m| m.stop_stream(sound));
    }
    fn crossfade_music_stream(
        &mut self,
        _name: &str,
        sound: &Arc<StreamedSound>,
        volume: f32,
        seconds: f32,
    ) {
        if let Ok(dec) = sound.decoder(true) {
            self.with_mixer(|m| m.crossfade_music_stream(dec, volume, seconds));
        }
    }
    fn play_directed(&mut self, id: u32, source: PcmSource, params: PlayParams) {
        self.with_mixer(|m| m.play_directed(id, source, params));
    }
    fn control_directed(&mut self, id: u32, cmd: DirectedCmd) {
        self.with_mixer(|m| m.control_directed(id, cmd));
    }
    /// Drops the old stream first (an output can refuse a second stream) and opens one on the current default
    /// output; the mixer, and so every playing voice and volume, carries over.
    fn restart(&mut self) -> Result<(), AudioError> {
        self.stream = None;
        self.stream = Some(open_stream(&self.mixer)?);
        Ok(())
    }
}
