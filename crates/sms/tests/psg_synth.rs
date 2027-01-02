//! SN76489 4-channel PSG (`0x7F`) latch/data command encoding and deterministic event synthesis tests.

use game::Event;
use sms::psg::{PsgSynth, encode_attenuation, encode_noise, encode_tone};

#[test]
fn sn76489_latch_and_data_bytes_encode_10_bit_tones_noise_and_4_bit_volume() {
    // Channel 0 tone divider 0x1A5:
    // Latch: 1 | (0 << 5) | (0 << 4) | 0x05 = 0x85
    // Data:  0 | 0x1A = 0x1A
    assert_eq!(encode_tone(0, 0x1A5), [0x85, 0x1A]);
    // Channel 2 attenuation 0x0F (silent): 1 | (2 << 5) | (1 << 4) | 0x0F = 0xDF
    assert_eq!(encode_attenuation(2, 0x0F), 0xDF);
    // Noise channel (ch 3) white noise (bit 2 = 1) + rate 1: 1 | (3 << 5) | 0 | 0x05 = 0xE5
    assert_eq!(encode_noise(true, 1), 0xE5);
}

#[test]
fn psg_synth_generates_deterministic_commands_and_silences_channels_when_done() {
    let events = [
        Event {
            kind: "coin",
            id: 0,
            value: 1,
        },
        Event {
            kind: "explode",
            id: 0,
            value: 0,
        },
    ];
    let mut s1 = PsgSynth::new();
    let mut s2 = PsgSynth::new();

    let cmds1 = s1.step(&events);
    let cmds2 = s2.step(&events);
    assert_eq!(cmds1, cmds2, "PSG synthesis must be 100% deterministic");
    assert!(
        !cmds1.is_empty(),
        "game events must trigger PSG port 0x7F writes"
    );

    // Advance 30 silent frames so all envelopes finish and channels return to attenuation 0xF.
    let mut saw_silence = false;
    for _ in 0..30 {
        let step_cmds = s1.step(&[]);
        if step_cmds.contains(&0x9F) || step_cmds.contains(&0xFF) {
            saw_silence = true;
        }
    }
    assert!(
        saw_silence,
        "completed envelopes must silence PSG channels back to 0xF"
    );
}
