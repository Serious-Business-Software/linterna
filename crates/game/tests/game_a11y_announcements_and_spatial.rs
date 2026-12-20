use fixed::Fx;
use game::a11y::{
    A11yRole, Announcement, OutOfRange, Politeness, SoundSide, SpatialRange, spatial_side,
};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
struct DummyConfig;

struct DefaultGame;

impl Game for DefaultGame {
    type Config = DummyConfig;
    type State = ();
    const NAME: &'static str = "default_a11y";
    const TICK_RATE: u32 = 30;
    fn init(_: &DummyConfig, _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
    fn draw(_: &(), _: &mut DrawList) {}
    fn view(_: &()) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(4),
        }
    }
}

struct AnnouncedGame;

const RULES: [Announcement; 3] = [
    Announcement::polite("door", "announce.door"),
    Announcement::assertive("hit", "announce.hit")
        .sides("announce.hit_left", "announce.hit_right")
        .cooldown_ms(250)
        .range(2, 10)
        .with_caption(),
    Announcement::polite("door", "announce.door_override"),
];

impl Game for AnnouncedGame {
    type Config = DummyConfig;
    type State = ();
    const NAME: &'static str = "announced_a11y";
    const TICK_RATE: u32 = 30;
    fn init(_: &DummyConfig, _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
    fn draw(_: &(), _: &mut DrawList) {}
    fn view(_: &()) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(4),
        }
    }
    fn announcements() -> &'static [Announcement] {
        &RULES
    }
}

#[test]
fn game_announcements_default_empty_and_builders_preserve_fields() {
    assert_eq!(DefaultGame::announcements(), &[]);
    let rules = AnnouncedGame::announcements();
    assert_eq!(rules.len(), 3);
    assert_eq!(rules[0].politeness, Politeness::Polite);
    assert_eq!(rules[0].cooldown_ms, None);
    assert_eq!(rules[0].range, None);
    assert!(!rules[0].emit_caption);
    assert_eq!(rules[1].politeness, Politeness::Assertive);
    assert_eq!(rules[1].key_left, Some("announce.hit_left"));
    assert_eq!(rules[1].key_right, Some("announce.hit_right"));
    assert_eq!(rules[1].cooldown_ms, Some(250));
    assert_eq!(
        rules[1].range,
        Some(SpatialRange {
            inner: 2,
            outer: 10
        })
    );
    assert!(rules[1].emit_caption);
    assert_eq!(rules[2].key, "announce.door_override");
    assert_ne!(A11yRole::Button, A11yRole::Dialog);
}

#[test]
fn politeness_serializes_as_snake_case() {
    assert_eq!(
        serde_json::to_string(&Politeness::Polite).unwrap(),
        "\"polite\""
    );
    assert_eq!(
        serde_json::to_string(&Politeness::Assertive).unwrap(),
        "\"assertive\""
    );
    let p: Politeness = serde_json::from_str("\"assertive\"").unwrap();
    assert_eq!(p, Politeness::Assertive);
}

#[test]
fn spatial_side_checks_range_overflow_and_pan_ratio() {
    let one = i64::from(Fx::ONE.raw());
    let hw = Fx::from_int(10);
    let r = Some(SpatialRange { inner: 1, outer: 5 });

    // Distance 0 with valid range is centered; invalid ranges drop even at distance 0 and half_width <= 0.
    assert_eq!(spatial_side([0, 0], hw, r), Ok(None));
    assert_eq!(
        spatial_side([0, 0], Fx::ZERO, Some(SpatialRange { inner: 0, outer: 0 })),
        Err(OutOfRange)
    );
    assert_eq!(
        spatial_side(
            [0, 0],
            Fx::from_int(-5),
            Some(SpatialRange { inner: 5, outer: 3 })
        ),
        Err(OutOfRange)
    );
    assert_eq!(spatial_side([5 * one, 0], hw, r), Err(OutOfRange));
    assert_eq!(spatial_side([0, 0], Fx::ZERO, None), Ok(None));
    assert_eq!(spatial_side([5 * one, 0], Fx::from_int(-1), None), Ok(None));

    // Exact 34/100 ratio boundary against half_width = 10 -> ceil(10 * 65536 * 34 / 100) = 222823 raw.
    let edge = (10 * one * 34 + 99) / 100;
    assert_eq!(spatial_side([-edge, 0], hw, r), Ok(Some(SoundSide::Left)));
    assert_eq!(spatial_side([edge, 0], hw, r), Ok(Some(SoundSide::Right)));
    assert_eq!(spatial_side([edge - 1, 0], hw, r), Ok(None));
    assert_eq!(spatial_side([-(edge - 1), 0], hw, r), Ok(None));

    // Extreme i64::MIN / i64::MAX must never panic or overflow.
    assert_eq!(spatial_side([i64::MIN, i64::MIN], hw, r), Err(OutOfRange));
    assert_eq!(
        spatial_side([i64::MIN, 0], hw, None),
        Ok(Some(SoundSide::Left))
    );
    assert_eq!(
        spatial_side([i64::MAX, 0], hw, None),
        Ok(Some(SoundSide::Right))
    );
}
