//! An emitter saves and restores exactly: its config, every slot, the spawn credit, queued bursts and whether it
//! emits, so a restored emitter hashes, ticks and draws the same as the one that was saved.

use fixed::{Fx, WorldPos};
use game::particles::{Emitter, EmitterConfig, ParticleShape};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, SpriteId, StateHasher};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[AtlasRect::new(0, 0, 0, 4, 4)],
    sprites: &[AtlasSprite::new("spark", 0, 1)],
};
const SPARK: SpriteId = SpriteId::new(&ATLAS, 0);

fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn hash(emitter: &Emitter) -> String {
    let mut h = StateHasher::new();
    emitter.hash(&mut h);
    h.finish().to_hex()
}

fn drawn(emitter: &Emitter) -> Vec<(u32, DrawItem)> {
    let mut out = DrawList::default();
    emitter.draw(&mut out, 100);
    out.items()
        .iter()
        .map(|(id, _, item)| (*id, item.clone()))
        .collect()
}

/// A busy emitter: continuous spawning with a fractional credit, a queued burst and particles of every age.
fn busy() -> Emitter {
    let config = EmitterConfig {
        spawn_rate: "0.4".into(),
        cap: 40,
        shape: ParticleShape::Square,
        pixel: "0.0625".into(),
        layer: 3,
        colors: vec![Color::Yellow, Color::Red],
        ..EmitterConfig::default()
    };
    let mut emitter = Emitter::new(config, at(1030, -7)).unwrap();
    for tick in 0..37 {
        if tick % 9 == 0 {
            emitter.burst(5);
        }
        emitter.tick(11, tick, 2);
    }
    emitter.set_position(at(-3, 4));
    emitter.burst(3);
    emitter
}

#[test]
fn a_saved_emitter_restores_exactly_and_plays_on_the_same() {
    let mut original = busy();
    let json = serde_json::to_string(&original).unwrap();
    let mut restored: Emitter = serde_json::from_str(&json).unwrap();
    assert_eq!(hash(&restored), hash(&original));
    assert_eq!(restored.live(), original.live());
    assert_eq!(restored.slots(), original.slots());
    assert_eq!(restored.position(), original.position());
    assert_eq!(drawn(&restored), drawn(&original));
    for tick in 37..120 {
        original.tick(11, tick, 2);
        restored.tick(11, tick, 2);
        assert_eq!(hash(&restored), hash(&original), "tick {tick}");
    }
    assert_eq!(drawn(&restored), drawn(&original));
    assert_eq!(serde_json::to_string(&restored).unwrap(), {
        serde_json::to_string(&original).unwrap()
    });
}

#[test]
fn a_stopped_emitter_stays_stopped_and_the_sprite_is_set_again() {
    let config = EmitterConfig {
        sprite: Some(SPARK),
        ..EmitterConfig::default()
    };
    let mut emitter = Emitter::new(config, at(0, 0)).unwrap();
    emitter.set_continuous(false);
    emitter.burst(4);
    emitter.tick(1, 0, 0);
    let json = serde_json::to_value(&emitter).unwrap();
    let mut restored: Emitter = serde_json::from_value(json).unwrap();
    assert!(!restored.continuous());
    assert!(
        drawn(&restored)
            .iter()
            .all(|(_, item)| matches!(item, DrawItem::Circle { .. }))
    );
    restored.set_sprite(Some(SPARK));
    assert_eq!(restored.config().sprite, Some(SPARK));
    assert_eq!(drawn(&restored), drawn(&emitter));
}

#[test]
fn a_save_that_does_not_fit_its_config_is_refused() {
    let emitter = busy();
    let mut json = serde_json::to_value(&emitter).unwrap();
    json["slots"].as_array_mut().unwrap().pop();
    assert!(serde_json::from_value::<Emitter>(json).is_err());
    let mut json = serde_json::to_value(&emitter).unwrap();
    json["config"]["cap"] = 0.into();
    assert!(serde_json::from_value::<Emitter>(json).is_err());
}
