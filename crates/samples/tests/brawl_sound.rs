//! Knockabout's sound: every event the game can emit plays something or switches the music, every sound decodes
//! from the embedded files, the music and the crowd stream while the hits are decoded at load, and the victory sting
//! fades the stage music first.

use linterna::audio::{AudioCommand, AudioConfig, Bus, NullBackend};
use linterna::prelude::*;
use samples::brawl::fight::Cue;
use samples::brawl::roster::{Brawler, Stage};
use samples::brawl::sounds::{self, Line, OTHERS};
use std::path::Path;

/// Every event kind the game emits.
fn kinds() -> Vec<&'static str> {
    let mut all: Vec<&'static str> = OTHERS.to_vec();
    let lines = [
        Line::Intro,
        Line::Win,
        Line::Effort1,
        Line::Effort2,
        Line::Effort3,
        Line::Hurt,
        Line::Ko,
    ];
    for b in Brawler::ALL {
        all.extend(lines.map(|l| sounds::voice(b, l)));
        all.extend([sounds::called(b), sounds::wins(b)]);
        for cue in [
            Cue::Effort(b, 1),
            Cue::Effort(b, 3),
            Cue::Hurt(b),
            Cue::Ko(b),
        ] {
            all.push(sounds::cue(cue));
        }
    }
    for s in Stage::ALL {
        all.extend([sounds::stage(s), sounds::music(s)]);
    }
    all.extend([
        sounds::round(1, false),
        sounds::round(2, false),
        sounds::round(2, true),
    ]);
    for heavy in [false, true] {
        all.extend([
            sounds::cue(Cue::Whoosh { heavy }),
            sounds::cue(Cue::Punch { heavy }),
        ]);
    }
    all.extend([Cue::Fall, Cue::Gasp, Cue::Ratchet, Cue::Time].map(sounds::cue));
    all
}

#[test]
fn every_event_plays_a_sound_or_switches_the_music() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/brawl");
    let config = AudioConfig::from_file(&dir.join("audio.json")).unwrap();
    for rel in config.sounds.values() {
        let bytes = std::fs::read(dir.join(rel)).unwrap();
        assert_eq!(&bytes[..4], b"OggS", "{rel}");
    }
    let mut player = sounds::sounds().player(NullBackend::recording()).unwrap();
    for name in ["music_title", "music_market", "music_harbor", "crowd_loop"] {
        assert!(player.is_streamed(name), "{name} streams");
    }
    for name in [
        "punch_light",
        "punch_heavy",
        "whoosh_light",
        "menu_move",
        "ann_fight",
    ] {
        assert!(!player.is_streamed(name), "{name} is decoded at load");
    }
    let kinds = kinds();
    assert!(kinds.len() > 60);
    for kind in kinds {
        player.handle_events(
            &[Event {
                kind,
                id: 0,
                value: 0,
            }],
            0.0,
            160.0,
        );
        let played = player.backend().recorded().iter().any(|p| p.sound == kind);
        let music = config.music_events.get(kind).map(|m| m.sound.as_str());
        let switched = player.backend().music_playing() == music && music.is_some();
        assert!(played || switched, "{kind} plays nothing");
    }
    assert!(
        player
            .backend()
            .recorded()
            .iter()
            .filter(|p| !p.looping)
            .all(|p| p.bus == Bus::Sfx || p.sound == "victory"),
        "only the sting and the music play on the music bus"
    );
}

#[test]
fn the_crowd_loops_until_the_victory_sting_fades_the_stage_music_or_the_title_stops_it() {
    let mut player = sounds::sounds().player(NullBackend::recording()).unwrap();
    let event = |kind| {
        [Event {
            kind,
            id: 0,
            value: 0,
        }]
    };
    player.handle_events(&event("music_market"), 0.0, 160.0);
    player.handle_events(&event("crowd_loop"), 0.0, 160.0);
    let crowd = player.backend().recorded().last().unwrap();
    assert!(
        crowd.sound == "crowd_loop" && crowd.looping,
        "the crowd loops"
    );
    player.handle_events(&event("victory"), 0.0, 160.0);
    let commands = player.backend().commands().to_vec();
    assert!(
        commands
            .iter()
            .any(|c| matches!(c, AudioCommand::StopSound { sound } if sound == "crowd_loop")),
        "the victory stops the crowd: {commands:?}"
    );
    assert!(
        commands.iter().any(|c| matches!(
            c,
            AudioCommand::FadeBus {
                bus: Bus::Music,
                ..
            }
        )),
        "{commands:?}"
    );
    let sting = player.backend().recorded().last().unwrap();
    assert_eq!((sting.sound.as_str(), sting.bus), ("victory", Bus::Music));
    player.handle_events(&event("crowd_loop"), 0.0, 160.0);
    player.backend_mut().clear_recorded();
    player.handle_events(&event("music_title"), 0.0, 160.0);
    let commands = player.backend().commands();
    assert!(
        commands
            .iter()
            .any(|c| matches!(c, AudioCommand::StopSound { sound } if sound == "crowd_loop")),
        "{commands:?}"
    );
    assert_eq!(player.backend().music_playing(), Some("music_title"));
}
