use audio::captions::Captions;
use audio::{AudioConfig, AudioPlayer, Falloff, NullBackend, spatial_gain_and_pan_3d};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::{Event, EventPosition3d, EventPositions, EventPositions3d, WorldPos};

#[test]
fn audio_3d_pans_listener_relative_azimuth_and_suppresses_out_of_range_captions() {
    let falloff = Falloff {
        inner: 2,
        outer: 10,
    };
    assert_eq!(
        spatial_gain_and_pan_3d(
            WorldPos3::ORIGIN,
            QuatFx::IDENTITY,
            WorldPos3::ORIGIN,
            falloff
        ),
        Some((1.0, 0.0))
    );
    let overhead = WorldPos3::from_units(Fx::ZERO, Fx::ONE, Fx::ZERO);
    assert_eq!(
        spatial_gain_and_pan_3d(WorldPos3::ORIGIN, QuatFx::IDENTITY, overhead, falloff),
        Some((1.0, 0.0))
    );
    let east = WorldPos3::from_units(Fx::from_int(4), Fx::ZERO, Fx::ZERO);
    let (_, pan_id) =
        spatial_gain_and_pan_3d(WorldPos3::ORIGIN, QuatFx::IDENTITY, east, falloff).unwrap();
    assert!((pan_id - 1.0).abs() < 1e-4);
    let face_east = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN.neg());
    let (_, pan_turned) =
        spatial_gain_and_pan_3d(WorldPos3::ORIGIN, face_east, east, falloff).unwrap();
    assert!(pan_turned.abs() < 1e-3);
    let out_of_range = WorldPos3::from_units(Fx::from_int(25), Fx::ZERO, Fx::ZERO);
    assert_eq!(
        spatial_gain_and_pan_3d(WorldPos3::ORIGIN, QuatFx::IDENTITY, out_of_range, falloff),
        None
    );

    let cfg: AudioConfig = serde_json::from_str(
        r#"{
            "sounds": { "ping": "ping.wav" },
            "events": {
                "ping": {
                    "sound": "ping",
                    "falloff": { "inner": 2, "outer": 10 },
                    "caption": "ping"
                }
            }
        }"#,
    )
    .unwrap();
    let evs = [Event {
        kind: "ping",
        id: 1,
        value: 0,
    }];
    let pos2 = EventPositions::new();
    let far_pos3 = EventPositions3d::from([(0usize, EventPosition3d(out_of_range))]);
    let mut caps = Captions::new(&cfg);
    caps.hear_3d(
        &evs,
        &pos2,
        &far_pos3,
        WorldPos::default(),
        10.0,
        Some((WorldPos3::ORIGIN, QuatFx::IDENTITY)),
    );
    assert!(caps.lines().is_empty());

    let east_pos3 = EventPositions3d::from([(0usize, EventPosition3d(east))]);
    caps.hear_3d(
        &evs,
        &pos2,
        &east_pos3,
        WorldPos::default(),
        10.0,
        Some((WorldPos3::ORIGIN, QuatFx::IDENTITY)),
    );
    assert_eq!(caps.lines(), vec!["ping >".to_string()]);

    let wav = hound_silence_wav();
    let mut player = AudioPlayer::new(NullBackend::recording(), cfg);
    player.load_sound_bytes("ping", &wav).unwrap();
    player.handle_events_at_3d(
        &evs,
        &pos2,
        &far_pos3,
        WorldPos::default(),
        10.0,
        Some((WorldPos3::ORIGIN, QuatFx::IDENTITY)),
    );
    assert!(player.backend().recorded().is_empty());

    player.handle_events_at_3d(
        &evs,
        &pos2,
        &east_pos3,
        WorldPos::default(),
        10.0,
        Some((WorldPos3::ORIGIN, QuatFx::IDENTITY)),
    );
    assert_eq!(player.backend().recorded().len(), 1);
    assert!((player.backend().recorded()[0].pan - 1.0).abs() < 1e-4);
}

fn hound_silence_wav() -> Vec<u8> {
    let mut out = Vec::new();
    let data_bytes = 64u32;
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&44100u32.to_le_bytes());
    out.extend_from_slice(&(44100u32 * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    out.resize(44 + data_bytes as usize, 0);
    out
}
