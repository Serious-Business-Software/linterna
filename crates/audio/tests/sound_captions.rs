//! QW-4a: captions for the sounds a tick plays, with the side they come from, from the audio config.

use audio::captions::{CAPTION_NS, Captions, MAX_CAPTIONS, Side};
use audio::{AudioConfig, AudioPlayer, NullBackend};
use game::{Fx, TickCtx, WorldPos};

fn world(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

const CONFIG: &str = r#"{
    "sounds": {"step": "step.wav", "door": "door.wav", "hit": "hit.wav"},
    "events": {
        "step": {"sound": "step", "caption": "footsteps", "falloff": {"inner": 4, "outer": 16}},
        "door": {"sound": "door", "caption": "door creaks", "pan_by_id": {"2": 12}},
        "hit": {"sound": "hit"}
    }
}"#;

fn captions() -> Captions {
    Captions::new(&AudioConfig::from_json(CONFIG).unwrap())
}

#[test]
fn a_caption_is_optional_and_round_trips() {
    let config = AudioConfig::from_json(CONFIG).unwrap();
    assert_eq!(config.events["step"].caption.as_deref(), Some("footsteps"));
    assert_eq!(config.events["hit"].caption, None);
    let json = serde_json::to_value(&config).unwrap();
    assert!(
        json["events"]["hit"].get("caption").is_none(),
        "no caption writes nothing"
    );
    assert_eq!(json["events"]["door"]["caption"], "door creaks");
    let empty = CONFIG.replace("\"door creaks\"", "\" \"");
    assert!(
        AudioConfig::from_json(&empty).is_err(),
        "an empty caption is refused"
    );
    let player = AudioPlayer::new(NullBackend::silent(), config.clone());
    assert_eq!(player.config(), &config);
}

#[test]
fn heard_sounds_get_lines_with_their_side() {
    let mut ctx = TickCtx::new(0, 0);
    ctx.emit_at("step", 1, 0, world(90, 0));
    ctx.emit_at("step", 1, 0, world(110, 0));
    ctx.emit_at("step", 1, 0, world(101, 0));
    ctx.emit("hit", 0, 0);
    let mut c = captions();
    c.hear(ctx.events(), ctx.event_positions(), world(100, 0), 16.0);
    assert_eq!(c.lines(), ["< footsteps", "footsteps >", "footsteps"]);
    assert_eq!(c.shown()[0].side, Some(Side::Left));

    let mut ctx = TickCtx::new(0, 1);
    ctx.emit("door", 2, 0);
    ctx.emit("door", 3, 0);
    let mut c = captions();
    c.hear(ctx.events(), ctx.event_positions(), world(0, 0), 16.0);
    assert_eq!(
        c.lines(),
        ["door creaks >", "door creaks"],
        "legacy pan by id, and none"
    );
}

#[test]
fn a_sound_out_of_reach_has_no_caption() {
    let mut ctx = TickCtx::new(0, 0);
    ctx.emit_at("step", 1, 0, world(200, 0));
    let mut c = captions();
    c.hear(ctx.events(), ctx.event_positions(), world(100, 0), 16.0);
    assert!(c.lines().is_empty());
}

#[test]
fn repeats_refresh_and_old_lines_go() {
    let mut c = captions();
    let tick = |c: &mut Captions, kinds: &[(&'static str, u32)]| {
        let mut ctx = TickCtx::new(0, 0);
        for (kind, id) in kinds {
            ctx.emit(kind, *id, 0);
        }
        c.hear(ctx.events(), ctx.event_positions(), world(0, 0), 16.0);
    };
    tick(&mut c, &[("door", 3)]);
    c.advance(2_000_000_000);
    tick(&mut c, &[("door", 3)]);
    assert_eq!(c.lines(), ["door creaks"], "a repeat shows once");
    assert_eq!(
        c.shown()[0].left_ns,
        CAPTION_NS,
        "and starts its time again"
    );
    c.advance(CAPTION_NS - 1);
    assert_eq!(c.lines().len(), 1);
    c.advance(1);
    assert!(c.lines().is_empty(), "gone after three seconds");

    tick(&mut c, &[("door", 3), ("door", 2), ("step", 1)]);
    let mut ctx = TickCtx::new(0, 0);
    ctx.emit_at("step", 1, 0, world(-10, 0));
    c.hear(ctx.events(), ctx.event_positions(), world(0, 0), 16.0);
    assert_eq!(c.lines().len(), MAX_CAPTIONS);
    assert_eq!(c.lines()[0], "door creaks >", "the oldest went");
    c.clear();
    assert!(c.shown().is_empty());
}
