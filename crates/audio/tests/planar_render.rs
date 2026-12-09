//! `render_planar`, which the Web Audio backend's script processor uses to play streamed sounds, gives the same
//! mix as `render_stereo` split into left and right, and reuses its scratch buffer.

use audio::{Bus, Mixer, PlayParams, SoundData, StreamedSound, render_planar};
use std::num::{NonZeroU8, NonZeroU32};
use std::sync::Arc;

fn streamed(frames: usize) -> Arc<StreamedSound> {
    let planar: Vec<Vec<f32>> = (0..2)
        .map(|c| {
            (0..frames)
                .map(|i| 0.4 * (i as f32 * 0.01 * (c + 2) as f32).sin())
                .collect()
        })
        .collect();
    let mut enc = vorbis_enc::EncoderBuilder::new(
        NonZeroU32::new(44_100).unwrap(),
        NonZeroU8::new(2).unwrap(),
        Vec::new(),
    )
    .stream_serial(5)
    .build()
    .unwrap();
    enc.encode_audio_block(&planar).unwrap();
    Arc::new(StreamedSound::from_ogg(enc.finish().unwrap()).unwrap())
}

fn mixer(sound: &Arc<StreamedSound>) -> Mixer {
    let mut m = Mixer::new(48_000);
    m.set_volume(Bus::Music, 0.6);
    m.play_music_stream(sound.decoder(true).unwrap(), 0.9);
    let blip = SoundData::from_mono(22_050, (0..3_000).map(|i| (i % 50) as f32 / 50.0).collect());
    let params = PlayParams {
        bus: Bus::Sfx,
        volume: 0.5,
        pan: 0.4,
        looping: false,
    };
    m.play_one_shot(Arc::new(blip.unwrap()), params);
    m.play_stream(sound.decoder(false).unwrap(), params);
    m
}

#[test]
fn planar_rendering_splits_the_stereo_mix() {
    let sound = streamed(20_000);
    let (mut planar, mut stereo) = (mixer(&sound), mixer(&sound));
    let mut scratch = Vec::new();
    for block in [4096, 4096, 1000, 4096, 256] {
        let (mut left, mut right) = (vec![1.0; block], vec![1.0; block]);
        render_planar(&mut planar, &mut scratch, &mut left, &mut right);
        let mut want = vec![0.0; block * 2];
        stereo.render_stereo(&mut want);
        for i in 0..block {
            assert_eq!([left[i], right[i]], [want[2 * i], want[2 * i + 1]]);
        }
        assert!(left.iter().any(|s| *s != 0.0));
    }
    assert_eq!(
        scratch.len(),
        4096 * 2,
        "scratch grows only to the longest block"
    );
}

#[test]
fn planar_rendering_fills_the_shorter_channel_length() {
    let sound = streamed(5_000);
    let mut m = mixer(&sound);
    let (mut scratch, mut left, mut right) = (Vec::new(), vec![9.0; 300], vec![9.0; 200]);
    render_planar(&mut m, &mut scratch, &mut left, &mut right);
    assert!(left[..200].iter().all(|s| s.abs() <= 1.0));
    assert!(left[200..].iter().all(|s| *s == 9.0));
    assert!(right.iter().all(|s| s.abs() <= 1.0));
}
