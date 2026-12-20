use audio::captions::{Captions, SIDE_PAN, Side, side_for_pan};
use audio::events::AudioConfig;
use game::a11y::{Politeness, SoundSide};
use game::{Event, EventPosition, EventPositions, Fx, WorldPos};
use std::collections::BTreeSet;

fn cfg(events_json: &str) -> Result<AudioConfig, audio::AudioError> {
    let json = format!(r#"{{"sounds": {{"step": "assets/step.wav"}}, "events": {events_json}}}"#);
    AudioConfig::from_json(&json)
}

#[test]
fn side_export_and_side_for_pan_match_threshold() {
    let _: SoundSide = Side::Left;
    assert_eq!(side_for_pan(-SIDE_PAN), Some(SoundSide::Left));
    assert_eq!(side_for_pan(SIDE_PAN), Some(SoundSide::Right));
    assert_eq!(side_for_pan(-(SIDE_PAN - 0.01)), None);
    assert_eq!(side_for_pan(SIDE_PAN - 0.01), None);
}

#[test]
fn event_sound_parses_and_validates_caption_key_and_announce() {
    let legacy = cfg(r#"{"step": {"sound": "step", "caption": "footsteps"}}"#).unwrap();
    assert_eq!(legacy.events["step"].caption.as_deref(), Some("footsteps"));
    assert_eq!(legacy.events["step"].caption_key, None);
    assert_eq!(legacy.events["step"].announce, None);

    let full =
        cfg(r#"{"step": {"sound": "step", "caption_key": "sfx.step", "announce": "polite"}}"#)
            .unwrap();
    assert_eq!(full.events["step"].caption_key.as_deref(), Some("sfx.step"));
    assert_eq!(full.events["step"].announce, Some(Politeness::Polite));

    assert!(cfg(r#"{"step": {"sound": "step", "caption_key": "   "}}"#).is_err());
    assert!(cfg(r#"{"step": {"sound": "step", "announce": "assertive"}}"#).is_err());
    assert!(cfg(r#"{"step": {"sound": "step", "unknown_field": true}}"#).is_err());
}

#[test]
fn captions_hear_with_skip_events_and_push_line_avoid_duplicates() {
    let c = cfg(
        r#"{
            "step": {"sound": "step", "caption": "raw step", "caption_key": "sfx.step", "falloff": {"inner": 1, "outer": 10}},
            "door": {"sound": "step", "caption_key": "sfx.door", "announce": "polite"}
        }"#,
    )
    .unwrap();
    let mut caps = Captions::new(&c);
    let events = [
        Event {
            kind: "step",
            id: 1,
            value: 0,
        },
        Event {
            kind: "door",
            id: 2,
            value: 0,
        },
    ];
    let mut pos = EventPositions::default();
    pos.insert(
        0,
        EventPosition(WorldPos::from_units(Fx::from_int(-5), Fx::ZERO)),
    );
    let origin = WorldPos::from_units(Fx::ZERO, Fx::ZERO);

    // Legacy hear skips caption_key-only entries (door) and still uses caption for step.
    caps.hear(&[events[1]], &EventPositions::default(), origin, 10.0);
    assert!(caps.lines().is_empty());

    // skip_events prevents double-capturing announcer-owned events.
    caps.skip_events(BTreeSet::from(["door".to_string()]));
    caps.hear_with(&events, &pos, origin, 10.0, |key, _| match key {
        "sfx.step" => Some("pasos".into()),
        "sfx.door" => Some("puerta".into()),
        _ => None,
    });
    assert_eq!(caps.lines(), vec!["< pasos"]);

    caps.push_line("puerta".into(), Some(SoundSide::Right));
    assert_eq!(caps.lines(), vec!["< pasos", "puerta >"]);
    // Calling push_line with same (text, side) refreshes instead of duplicating.
    caps.push_line("puerta".into(), Some(SoundSide::Right));
    assert_eq!(caps.lines(), vec!["< pasos", "puerta >"]);

    let ev_sound = &c.events["step"];
    assert!(
        ev_sound
            .spatial_gain_pan(1, pos.get(&0), origin, 10.0)
            .is_some()
    );
}
