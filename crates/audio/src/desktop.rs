//! Desktop audio output backend powered by `cpal` and the pure-Rust `Mixer`.

use crate::backend::AudioBackend;
use crate::mixer::{Bus, BusVolumes, Mixer, PlayParams};
use crate::sound::{AudioError, SoundData};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{Arc, Mutex};

fn build_stream<T: cpal::SizedSample + cpal::FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mixer: Arc<Mutex<Mixer>>,
) -> Result<cpal::Stream, AudioError> {
    let channels = usize::from(config.channels).max(1);
    let mut scratch = vec![0.0f32; 2048];
    let stream = device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                let frames = data.len() / channels;
                let need = frames * 2;
                if scratch.len() < need {
                    scratch.resize(need, 0.0);
                }
                let stereo = &mut scratch[..need];
                if let Ok(mut m) = mixer.try_lock() {
                    m.render_stereo(stereo);
                } else {
                    stereo.fill(0.0);
                }
                for (frame_idx, out_frame) in data.chunks_exact_mut(channels).enumerate() {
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

/// Real-time desktop playback backend using the system default output device.
pub struct DesktopBackend {
    mixer: Arc<Mutex<Mixer>>,
    volumes: BusVolumes,
    _stream: cpal::Stream,
}

impl DesktopBackend {
    pub fn try_new() -> Result<DesktopBackend, AudioError> {
        if crate::devices_disabled() {
            return Err(AudioError::Device(
                "audio devices disabled by LINTERNA_NO_DEVICES".into(),
            ));
        }
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| AudioError::Device("no default audio output device".into()))?;
        let supported = device
            .default_output_config()
            .map_err(|e| AudioError::Device(format!("cannot query output config: {e}")))?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let mixer = Arc::new(Mutex::new(Mixer::new(config.sample_rate)));
        let _stream = match format {
            cpal::SampleFormat::F32 => build_stream::<f32>(&device, config, Arc::clone(&mixer))?,
            cpal::SampleFormat::I16 => build_stream::<i16>(&device, config, Arc::clone(&mixer))?,
            cpal::SampleFormat::U16 => build_stream::<u16>(&device, config, Arc::clone(&mixer))?,
            other => {
                return Err(AudioError::Device(format!(
                    "unsupported audio sample format {other:?}"
                )));
            }
        };
        Ok(DesktopBackend {
            mixer,
            volumes: BusVolumes::default(),
            _stream,
        })
    }

    fn with_mixer(&self, f: impl FnOnce(&mut Mixer)) {
        if let Ok(mut m) = self.mixer.lock() {
            f(&mut m);
        }
    }
}

impl AudioBackend for DesktopBackend {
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
}
