//! Render a patrol, alarm and escape to a new WAV file without opening a device.
use audio::{AudioConfig, AudioPlayer, RenderBackend};
use game::Event;
use hound::{SampleFormat, WavSpec, WavWriter};
use std::{f32::consts::TAU, io::Cursor};

const RATE: u32 = 24000;
const MONO: WavSpec = WavSpec {
    channels: 1,
    sample_rate: RATE,
    bits_per_sample: 16,
    sample_format: SampleFormat::Int,
};

fn synth(notes: &[i32], frames: u32) -> Result<Vec<u8>, hound::Error> {
    let mut bytes = Cursor::new(Vec::new());
    let mut writer = WavWriter::new(&mut bytes, MONO)?;
    let length = frames / notes.len() as u32;
    for &note in notes {
        let hz = 110. * 2f32.powf(note as f32 / 12.);
        for i in 0..length {
            let phase = TAU * hz * i as f32 / RATE as f32;
            let envelope = (i as f32 / 120.).min(1.) * (1. - i as f32 / length as f32).powi(2);
            let sample = (phase.sin() + 0.24 * (phase * 2.).sin()) * envelope;
            writer.write_sample((sample * 7500.) as i16)?;
        }
    }
    writer.finalize()?;
    Ok(bytes.into_inner())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = AudioConfig::from_json(include_str!("score.json"))?;
    let mut player = AudioPlayer::new(RenderBackend::new(RATE), config);
    for (name, notes) in [
        ("bass", &[0, 7, 3, 10][..]),
        ("pulse", &[19, 24, 22, 15, 19, 27, 22, 17]),
        ("rise", &[0, 3, 7, 10, 14, 15, 19, 22]),
        ("chase", &[0, 12, 7, 3, 10, 15, 5, 7]),
    ] {
        player.load_sound_bytes(name, &synth(notes, RATE * 2)?)?;
    }
    player.load_sound_bytes("bell", &synth(&[34, 39], RATE / 3)?)?;
    player.start_score()?;
    let path = std::env::args_os().nth(1).ok_or("supply a new WAV path")?;
    let file = std::fs::File::create_new(path)?;
    let mut writer = WavWriter::new(
        std::io::BufWriter::new(file),
        WavSpec {
            channels: 2,
            ..MONO
        },
    )?;
    let mut block = vec![0.; RATE as usize / 2];
    for quarter_second in 0..48 {
        let event = match quarter_second {
            5 => Some(("danger", 100)),
            13 => Some(("spotted", 0)),
            34 => Some(("danger", 0)),
            37 => Some(("safe", 0)),
            _ => None,
        };
        if let Some((kind, value)) = event {
            player.handle_events(&[Event { kind, value, id: 0 }], 0., 1.);
        }
        player.backend_mut().render_stereo(&mut block);
        for &sample in &block {
            writer.write_sample((sample * 32767.) as i16)?;
        }
    }
    writer.finalize()?;
    Ok(())
}
