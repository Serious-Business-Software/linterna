//! Verifies that `pan_by_id` entries are offsets from the listener (camera centre), not absolute world X.

use audio::{AudioConfig, AudioPlayer, NullBackend};
use game::Event;
use std::io::Cursor;

fn tiny_wav() -> Vec<u8> {
    let mut buf = Vec::new();
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 22_050,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::new(Cursor::new(&mut buf), spec).unwrap();
    for s in [0i16, 12_000, -12_000, 0] {
        w.write_sample(s).unwrap();
    }
    w.finalize().unwrap();
    buf
}

#[test]
fn pan_by_id_uses_offsets_relative_to_nonzero_listener() {
    let cfg = AudioConfig::from_json(
        r#"{
            "sounds": {"hit": "hit.wav"},
            "events": {
                "hit": {
                    "sound": "hit",
                    "bus": "sfx",
                    "volume": 1.0,
                    "pan_by_id": {"0": -15.0, "1": 15.0}
                }
            }
        }"#,
    )
    .unwrap();

    let mut player = AudioPlayer::new(NullBackend::recording(), cfg);
    player.load_sound_bytes("hit", &tiny_wav()).unwrap();

    let events = [
        Event {
            kind: "hit",
            id: 0,
            value: 0,
        },
        Event {
            kind: "hit",
            id: 1,
            value: 0,
        },
    ];
    // Real Pong camera centre is x = 512.0 with half_width = 16.0.
    player.handle_events(&events, 512.0, 16.0);
    let rec = player.backend().recorded();
    assert_eq!(rec.len(), 2);
    assert!(
        (rec[0].pan - (-15.0 / 16.0)).abs() < 1e-5,
        "expected left pan -0.9375, got {:?}",
        rec[0]
    );
    assert!(
        (rec[1].pan - (15.0 / 16.0)).abs() < 1e-5,
        "expected right pan +0.9375, got {:?}",
        rec[1]
    );

    // Explicit world positions passed to `handle_events_with_pos` remain absolute world X.
    player.backend_mut().clear_recorded();
    player.handle_events_with_pos(&events[..1], 512.0, 16.0, |_| Some(520.0));
    let rec = player.backend().recorded();
    assert_eq!(rec.len(), 1);
    assert!(
        (rec[0].pan - 0.5).abs() < 1e-5,
        "expected +0.5 pan for world x=520 with listener=512, got {:?}",
        rec[0]
    );
}
