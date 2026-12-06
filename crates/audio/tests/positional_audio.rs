//! Headless coverage for positional event audio and replay compatibility.

use audio::{AudioConfig, AudioPlayer, NullBackend};
use game::replay::{load_game_replay, verify};
use game::session::Session;
use game::{ConfigError, DrawList, Fx, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use std::io::Cursor;

fn world(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn player(falloff: &str) -> AudioPlayer<NullBackend> {
    let config = AudioConfig::from_json(&format!(
        r#"{{
            "sounds": {{"hit":"hit.wav"}},
            "events": {{"hit":{{"sound":"hit","volume":0.8,"pan_by_id":{{"4":-10}}{falloff}}}}}
        }}"#
    ))
    .unwrap();
    let mut data = Vec::new();
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 22_050,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = hound::WavWriter::new(Cursor::new(&mut data), spec).unwrap();
    wav.write_sample(16_000i16).unwrap();
    wav.finalize().unwrap();

    let mut player = AudioPlayer::new(NullBackend::recording(), config);
    player.load_sound_bytes("hit", &data).unwrap();
    player
}

const FALLOFF: &str = r#","falloff":{"inner":4,"outer":16}"#;

#[test]
fn positioned_events_use_distance_and_pan_relative_to_the_listener() {
    let mut ctx = TickCtx::new(0, 0);
    let listener = world(1023, -2);
    ctx.emit_at("hit", 4, 0, world(1025, -2));
    ctx.emit_at("hit", 4, 0, world(1019, -2));
    ctx.emit_at("hit", 4, 0, world(1029, 6));
    ctx.emit_at("hit", 4, 0, world(1023, 14));
    ctx.emit_at("hit", 4, 0, world(1023, 15));
    ctx.emit_at(
        "hit",
        4,
        0,
        WorldPos {
            chunk: [i32::MIN, i32::MAX],
            local: [Fx::ZERO; 2],
        },
    );

    let mut player = player(FALLOFF);
    player.handle_events_at(ctx.events(), ctx.event_positions(), listener, 16.0);

    let played: Vec<_> = player
        .backend()
        .recorded()
        .iter()
        .map(|sound| (sound.volume, sound.pan))
        .collect();
    assert_eq!(played, [(0.8, 0.125), (0.8, -0.25), (0.4, 0.375)]);
}

#[test]
fn equal_radii_cut_off_at_outer() {
    let mut ctx = TickCtx::new(0, 0);
    ctx.emit_at("hit", 4, 0, world(3, 0));
    ctx.emit_at("hit", 4, 0, world(4, 0));
    let mut player = player(r#","falloff":{"inner":4,"outer":4}"#);
    player.handle_events_at(ctx.events(), ctx.event_positions(), world(0, 0), 16.0);
    let played = player.backend().recorded();
    assert_eq!(played.len(), 1);
    assert_eq!(played[0].volume, 0.8);
}

#[test]
fn playback_uses_legacy_pan_and_volume_when_position_or_falloff_is_absent() {
    let mut ctx = TickCtx::new(0, 0);
    ctx.emit_at("hit", 4, 0, world(1029, 6));
    ctx.emit("hit", 4, 0);
    let listener = world(1023, -2);
    let mut legacy = player("");
    legacy.handle_events(ctx.events(), 1023.0, 16.0);
    let mut no_falloff = player("");
    no_falloff.handle_events_at(ctx.events(), ctx.event_positions(), listener, 16.0);
    assert_eq!(no_falloff.backend().recorded(), legacy.backend().recorded());

    let mut no_position = player(FALLOFF);
    no_position.handle_events_at(&ctx.events()[1..], &Default::default(), listener, 16.0);
    assert_eq!(
        no_position.backend().recorded(),
        &legacy.backend().recorded()[1..]
    );
}

#[test]
fn config_rejects_reversed_and_negative_radii() {
    for (inner, outer) in [(6, 4), (-1, 4), (0, -1)] {
        let config = format!(
            r#"{{
                "sounds":{{"hit":"hit.wav"}},
                "events":{{"hit":{{"sound":"hit","falloff":{{"inner":{inner},"outer":{outer}}}}}}}
            }}"#
        );
        assert!(AudioConfig::from_json(&config).is_err(), "{config}");
    }
}

struct PositionalGame;

impl Game for PositionalGame {
    type Config = ();
    type State = ();
    const NAME: &'static str = "positional";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }

    fn tick(_: &mut (), _: &Inputs, ctx: &mut TickCtx) {
        ctx.emit("hit", 4, 0);
        if ctx.tick() == 1 {
            ctx.emit_at("hit", 4, 0, world(1029, 6));
        }
    }

    fn hash(_: &(), _: &mut StateHasher) {}

    fn draw(_: &(), _: &mut DrawList) {}

    fn view(_: &()) -> View {
        unreachable!("the test runs headlessly")
    }
}

#[test]
fn replay_round_trip_and_seek_keep_positions_with_their_tick_and_event() {
    let mut session = Session::<PositionalGame>::new((), 0, 1).unwrap();
    let hash = session.step(&Inputs::default());
    assert_eq!(session.step(&Inputs::default()), hash);
    session.step(&Inputs::default());
    assert!(session.event_positions().is_empty());
    session.seek(2).unwrap();

    let listener = world(1023, -2);
    let mut live = player(FALLOFF);
    live.handle_events_at(session.events(), session.event_positions(), listener, 16.0);
    assert_eq!(live.backend().recorded()[1].volume, 0.4);

    let json = serde_json::to_string(&session.record()).unwrap();
    let replay = load_game_replay(&json).unwrap();
    assert_eq!(verify::<PositionalGame>(&replay).unwrap(), None);
    assert!(!replay.event_positions.contains_key(&0));
    assert!(!replay.event_positions.contains_key(&2));

    let mut playback = player(FALLOFF);
    playback.handle_event_records_at(
        &replay.events[1],
        &replay.event_positions[&1],
        listener,
        16.0,
    );
    assert_eq!(playback.backend().recorded(), live.backend().recorded());

    let mut old = serde_json::from_str::<serde_json::Value>(&json).unwrap();
    old.as_object_mut().unwrap().remove("event_positions");
    let old = load_game_replay(&old.to_string()).unwrap();
    assert!(old.event_positions.is_empty());
    assert_eq!(verify::<PositionalGame>(&old).unwrap(), None);
}
