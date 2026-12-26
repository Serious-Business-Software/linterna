//! Adding up sounds in whole numbers.

use handheld::sound::{Bus, FULL, Mixer, Play, RATE, VOICES, Wave};

/// A WAV file with one chunk before its samples that nobody asked for, as many tools write.
fn wav(format: u16, channels: u16, rate: u32, bits: u16, data: &[u8]) -> &'static [u8] {
    let mut file = b"RIFF\0\0\0\0WAVELIST\x03\0\0\0abc\0fmt \x10\0\0\0".to_vec();
    let block = channels * bits / 8;
    file.extend(format.to_le_bytes());
    file.extend(channels.to_le_bytes());
    file.extend(rate.to_le_bytes());
    file.extend((rate * u32::from(block)).to_le_bytes());
    file.extend(block.to_le_bytes());
    file.extend(bits.to_le_bytes());
    file.extend(b"data");
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    file.leak()
}

/// A stereo sound of our own rate, so it comes out as it is.
fn tone(sound: usize, left: &[i16]) -> Play {
    let sides = left.iter().flat_map(|s| [*s, 0]);
    let bytes: Vec<u8> = sides.flat_map(i16::to_le_bytes).collect();
    Play {
        wave: Wave::new(wav(1, 2, RATE, 16, &bytes)).unwrap(),
        sound,
        volume: FULL,
        bus: Bus::Sfx,
        looping: false,
    }
}

fn looped(play: Play) -> Play {
    let looping = true;
    Play { looping, ..play }
}

/// The left side of the next samples.
fn left(mixer: &mut Mixer, count: usize) -> Vec<i16> {
    let mut out = vec![[7; 2]; count];
    mixer.mix(&mut out);
    out.iter().map(|sample| sample[0]).collect()
}

fn full() -> Mixer {
    Mixer::new([FULL; 3])
}

#[test]
fn sounds_add_up_and_end() {
    let mut mixer = full();
    assert_eq!(left(&mut mixer, 3), [0; 3]);
    mixer.play(tone(0, &[100, 200, 300]));
    mixer.play(tone(1, &[-10, -20]));
    assert_eq!(left(&mut mixer, 5), [90, 180, 300, 0, 0]);
    assert_eq!(mixer.playing(), 0);
    mixer.play(looped(tone(0, &[1, 2, 3])));
    assert_eq!(left(&mut mixer, 7), [1, 2, 3, 1, 2, 3, 1]);
    assert_eq!(left(&mut mixer, 2), [2, 3], "it goes on where it was");
}

#[test]
fn too_loud_stops_at_the_top() {
    let mut mixer = full();
    for _ in 0..VOICES {
        mixer.play(looped(tone(0, &[i16::MAX, i16::MIN])));
    }
    mixer.music(Some(looped(tone(1, &[i16::MAX, i16::MIN]))));
    assert_eq!(
        left(&mut mixer, 4),
        [i16::MAX, i16::MIN, i16::MAX, i16::MIN]
    );
}

#[test]
fn volumes_multiply() {
    let mut mixer = Mixer::new([FULL / 2, FULL / 2, FULL]);
    let quiet = Play {
        volume: FULL / 4,
        ..tone(0, &[16_000])
    };
    let mut heard = |bus| {
        mixer.play(Play { bus, ..quiet });
        left(&mut mixer, 1)[0]
    };
    assert_eq!(
        [Bus::Master, Bus::Music, Bus::Sfx].map(&mut heard),
        [2_000, 1_000, 2_000]
    );
    let mut mixer = full();
    let wave = Wave::new(wav(1, 1, RATE, 16, &10_000i16.to_le_bytes())).unwrap();
    mixer.play(Play {
        wave,
        ..tone(0, &[1])
    });
    let mut out = [[0; 2]];
    mixer.mix(&mut out);
    assert_eq!(
        out,
        [[7_070; 2]],
        "a mono sound is as loud as on a computer"
    );
}

#[test]
fn other_rates_are_drawn_out_or_drawn_in() {
    let at = |rate, looping| {
        let bytes: Vec<u8> = [0i16, 0, 400, 0, -32_768, 0, 32_767, 0]
            .map(i16::to_le_bytes)
            .concat();
        let wave = Wave::new(wav(1, 2, rate, 16, &bytes)).unwrap();
        let mut mixer = full();
        mixer.play(Play {
            wave,
            looping,
            ..tone(0, &[1])
        });
        left(&mut mixer, 9)
    };
    assert_eq!(
        at(22_050, false),
        [0, 200, 400, -16_184, -32_768, -1, 32_767, 32_767, 0]
    );
    assert_eq!(at(22_050, true)[6..], [32_767, 16_383, 0]);
    assert_eq!(at(88_200, true)[..4], [0, -32_768, 0, -32_768]);
    // A second is a second: the rate has no drift to speak of.
    let mut mixer = full();
    let second = vec![128; 11_025];
    let wave = Wave::new(wav(1, 1, 11_025, 8, second.leak())).unwrap();
    mixer.play(Play {
        wave,
        ..tone(0, &[1])
    });
    left(&mut mixer, 44_099);
    assert_eq!(mixer.playing(), 1);
    left(&mut mixer, 2);
    assert_eq!(mixer.playing(), 0);
}

#[test]
fn stopping_leaves_the_rest() {
    let mut mixer = full();
    let start = |mixer: &mut Mixer| {
        mixer.stop_bus(Bus::Master);
        assert_eq!(mixer.playing(), 0);
        mixer.play(looped(tone(0, &[1])));
        mixer.play(looped(tone(1, &[10])));
        let bus = Bus::Music;
        mixer.play(Play {
            bus,
            ..looped(tone(2, &[100]))
        });
        mixer.music(Some(Play {
            bus,
            ..looped(tone(0, &[1_000]))
        }));
    };
    start(&mut mixer);
    mixer.stop(0);
    assert_eq!(left(&mut mixer, 1), [110]);
    start(&mut mixer);
    mixer.stop_bus(Bus::Sfx);
    assert_eq!(left(&mut mixer, 1), [1_100]);
    start(&mut mixer);
    mixer.stop_bus(Bus::Music);
    assert_eq!(left(&mut mixer, 1), [11]);
    start(&mut mixer);
    mixer.music(None);
    assert_eq!(left(&mut mixer, 1), [111]);
}

#[test]
fn one_sound_too_many_ends_the_oldest() {
    let mut mixer = full();
    for sound in 0..=VOICES {
        mixer.play(looped(tone(sound, &[[1, 2, 0][sound.min(2)]])));
    }
    assert_eq!(mixer.playing(), VOICES);
    assert_eq!(
        left(&mut mixer, 1)[0] & 3,
        2,
        "the first is gone, the second is not"
    );
}
