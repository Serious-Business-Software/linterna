//! Teatime's sounds load and decode, every sound the tour plays has a caption, and the captions name the side a
//! sound comes from: the kettle on the right, the parlour clock on the left.

use linterna::audio::captions::Captions;
use linterna::audio::{AudioConfig, NullBackend};
use linterna::game::session::Session;
use linterna::prelude::*;
use teatime::{Teatime, TeatimeConfig, tour};

#[test]
fn every_sound_decodes_and_nothing_plays_until_asked() {
    let player = teatime::sounds::sounds()
        .player(NullBackend::recording())
        .expect("the config loads and every file decodes");
    assert!(player.backend().recorded().is_empty());
}

#[test]
fn every_sound_the_tour_plays_has_a_caption() {
    let config = AudioConfig::from_json(include_str!("../audio.json")).unwrap();
    let replay = tour::replay();
    for event in replay.events.iter().flatten() {
        let sound = config
            .events
            .get(&event.kind)
            .unwrap_or_else(|| panic!("no sound for {}", event.kind));
        assert!(sound.caption.is_some(), "{} has no caption", event.kind);
    }
}

#[test]
fn captions_say_where_each_sound_comes_from() {
    let config = AudioConfig::from_json(include_str!("../audio.json")).unwrap();
    let mut captions = Captions::new(&config);
    let mut session = Session::<Teatime>::new(TeatimeConfig::default(), tour::SEED, 60).unwrap();
    let listener = <Teatime as Game>::view(session.state()).center;
    let mut heard = Vec::new();
    for inputs in tour::inputs() {
        session.step(&inputs);
        captions.hear(session.events(), session.event_positions(), listener, 80.0);
        heard.extend(captions.lines());
        captions.clear();
    }
    for line in [
        "kettle whistles >",
        "< clock chimes",
        "< door creaks",
        "door creaks >",
        "tin rattles >",
        "< footsteps",
        "footsteps >",
    ] {
        assert!(heard.iter().any(|h| h == line), "never heard {line:?}");
    }
}
