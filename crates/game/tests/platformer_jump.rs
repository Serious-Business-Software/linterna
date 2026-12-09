//! `game::platformer::Jump`: coyote time and jump buffering open for exactly their configured ticks, letting go
//! early cuts a jump to a known height, the apex hang and fall cap change the arc by known amounts, and the state
//! saves, loads and hashes so a replay carries on the same.

use fixed::Fx;
use game::platformer::{Jump, JumpConfig};
use game::{HashState, StateHasher};

/// Whole-unit numbers so heights can be added up by hand: a jump at 8 loses 1 a tick going up.
fn whole() -> JumpConfig {
    JumpConfig {
        coyote_ticks: 6,
        buffer_ticks: 7,
        jump_speed: Fx::from_int(8),
        rise_gravity: Fx::ONE,
        fall_gravity: Fx::from_int(2),
        max_fall: Fx::from_int(5),
        cut_speed: Fx::from_int(2),
        apex_speed: Fx::ZERO,
        apex_gravity: Fx::ONE,
    }
}

/// A body on a flat floor at height zero.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Body {
    #[serde(with = "game::serde_fx")]
    y: Fx,
    #[serde(with = "game::serde_fx")]
    vy: Fx,
    on_ground: bool,
    jump: Jump,
}

impl Body {
    fn standing() -> Body {
        Body {
            y: Fx::ZERO,
            vy: Fx::ZERO,
            on_ground: true,
            jump: Jump::default(),
        }
    }

    /// One tick; returns whether a jump started.
    fn tick(&mut self, config: &JumpConfig, held: bool) -> bool {
        let step = self.jump.step(config, self.on_ground, held, self.vy);
        self.vy = step.vy;
        self.y += self.vy;
        self.on_ground = self.y <= Fx::ZERO;
        if self.on_ground {
            self.y = Fx::ZERO;
            self.vy = Fx::ZERO;
        }
        step.jumped
    }

    fn hash(&self) -> String {
        let mut h = StateHasher::new();
        h.write_fx(self.y);
        h.write_fx(self.vy);
        h.write(&self.on_ground);
        self.jump.hash(&mut h);
        h.finish().to_hex()
    }
}

/// On the ground on tick 0, in the air from tick 1, jump first pressed on tick `n`: did it jump?
fn press_after_leaving(config: &JumpConfig, n: u32) -> bool {
    let mut jump = Jump::default();
    assert!(!jump.step(config, true, false, Fx::ZERO).jumped);
    for _ in 1..n {
        assert!(!jump.step(config, false, false, Fx::ZERO).jumped);
    }
    jump.step(config, false, true, Fx::ZERO).jumped
}

#[test]
fn coyote_time_lasts_exactly_its_ticks() {
    let config = whole();
    for n in 1..=6 {
        assert!(
            press_after_leaving(&config, n),
            "tick {n} is in coyote time"
        );
    }
    assert!(!press_after_leaving(&config, 7));
    assert!(!press_after_leaving(&config, 40));

    let none = JumpConfig {
        coyote_ticks: 0,
        ..config
    };
    assert!(!press_after_leaving(&none, 1));
    assert!(Jump::default().step(&none, true, true, Fx::ZERO).jumped);
}

#[test]
fn coyote_time_gives_one_jump_not_two() {
    let config = whole();
    let mut jump = Jump::default();
    jump.step(&config, true, false, Fx::ZERO);
    assert!(jump.step(&config, false, true, Fx::ZERO).jumped);
    assert!(!jump.can_jump(&config));
    assert!(!jump.step(&config, false, false, Fx::ZERO).jumped);
    assert!(!jump.step(&config, false, true, Fx::ZERO).jumped);
}

/// In the air since forever, jump tapped on tick 0 and let go, the ground reached on tick `d`: did it jump then?
fn land_after_press(config: &JumpConfig, d: u32) -> bool {
    let mut jump = Jump::default();
    assert!(!jump.step(config, false, true, Fx::ZERO).jumped);
    assert!(jump.buffered(config));
    for _ in 1..d {
        assert!(!jump.step(config, false, false, Fx::ZERO).jumped);
    }
    jump.step(config, true, false, Fx::ZERO).jumped
}

#[test]
fn a_buffered_press_waits_exactly_its_ticks() {
    let config = whole();
    for d in 1..=7 {
        assert!(
            land_after_press(&config, d),
            "landing {d} ticks after the press"
        );
    }
    assert!(!land_after_press(&config, 8));

    let none = JumpConfig {
        buffer_ticks: 0,
        ..config
    };
    assert!(!land_after_press(&none, 1));
}

#[test]
fn holding_jump_through_a_landing_does_not_jump_again() {
    let config = whole();
    let mut jump = Jump::default();
    jump.step(&config, false, true, Fx::ZERO);
    for _ in 1..8 {
        jump.step(&config, false, true, Fx::ZERO);
    }
    assert!(!jump.step(&config, true, true, Fx::ZERO).jumped);
    assert!(!jump.step(&config, true, true, Fx::ZERO).jumped);
    assert!(!jump.step(&config, true, false, Fx::ZERO).jumped);
    assert!(jump.step(&config, true, true, Fx::ZERO).jumped);
}

/// Jumps from the floor holding jump for `hold` ticks; the highest point and the ticks until landing.
fn arc(config: &JumpConfig, hold: u32) -> (Fx, u32) {
    let mut body = Body::standing();
    let mut top = Fx::ZERO;
    for tick in 0..200 {
        let jumped = body.tick(config, tick < hold);
        assert_eq!(jumped, tick == 0, "tick {tick}");
        top = top.max(body.y);
        if body.on_ground {
            return (top, tick);
        }
    }
    panic!("never landed");
}

#[test]
fn letting_go_early_cuts_the_jump_to_a_known_height() {
    let config = whole();
    // Held: 7 + 6 + 5 + 4 + 3 + 2 + 1 = 28.
    assert_eq!(arc(&config, 100).0, Fx::from_int(28));
    // Let go on tick 2: 7 + 6, then the speed of 6 is cut to 2 and gravity leaves 1.
    assert_eq!(arc(&config, 2).0, Fx::from_int(14));
    // A tap still jumps; the cut on tick 1 leaves 7 + 1.
    assert_eq!(arc(&config, 1).0, Fx::from_int(8));
    // Letting go below the cut speed changes nothing.
    assert_eq!(arc(&config, 7).0, Fx::from_int(28));

    let fixed_height = JumpConfig {
        cut_speed: Fx::from_int(8),
        ..config
    };
    assert_eq!(arc(&fixed_height, 1).0, Fx::from_int(28));
}

#[test]
fn falls_speed_up_to_the_cap() {
    let config = whole();
    let mut jump = Jump::default();
    let mut vy = Fx::ZERO;
    let mut speeds = Vec::new();
    for _ in 0..4 {
        vy = jump.step(&config, false, false, vy).vy;
        speeds.push(vy);
    }
    assert_eq!(speeds, [-2, -4, -5, -5].map(Fx::from_int));
}

#[test]
fn the_apex_hang_floats_the_top_of_a_held_jump() {
    let config = JumpConfig {
        apex_speed: Fx::from_int(2),
        apex_gravity: Fx::ratio(1, 4),
        ..whole()
    };
    // Up to 28 as before, then speeds under 2 lose a quarter a tick: 28 + 0.75 + 0.5 + 0.25 = 29.5.
    let (top, landed) = arc(&config, 100);
    assert_eq!(top, Fx::ratio(59, 2));
    assert!(landed > arc(&whole(), 100).1);
    // Not holding jump, there is no hang: a tap lands as it does without one.
    assert_eq!(arc(&config, 1), arc(&whole(), 1));
}

/// Jump held on a fixed pattern: taps, long holds, presses just before landing.
fn held_on(tick: u32) -> bool {
    matches!(tick % 37, 0..=2 | 9..=20 | 30) || tick % 53 == 5
}

#[test]
fn runs_repeat_and_a_saved_jump_carries_on_the_same() {
    let config = JumpConfig::default();
    let run = || {
        let mut body = Body::standing();
        let mut jumps = 0;
        let hashes: Vec<String> = (0..300)
            .map(|tick| {
                jumps += u32::from(body.tick(&config, held_on(tick)));
                body.hash()
            })
            .collect();
        (hashes, jumps)
    };
    let (hashes, jumps) = run();
    assert_eq!(run(), (hashes.clone(), jumps));
    assert!(jumps >= 5, "{jumps} jumps");

    let mut body = Body::standing();
    for tick in 0..150 {
        body.tick(&config, held_on(tick));
    }
    let json = serde_json::to_string(&body).unwrap();
    let mut loaded: Body = serde_json::from_str(&json).unwrap();
    assert_eq!(serde_json::to_string(&loaded).unwrap(), json);
    assert_eq!(loaded.jump, body.jump);
    for tick in 150..300 {
        loaded.tick(&config, held_on(tick));
        assert_eq!(loaded.hash(), hashes[tick as usize], "tick {tick}");
    }
}

#[test]
fn the_hash_and_the_config_cover_every_field() {
    let config = whole();
    let mut a = Jump::default();
    let mut b = Jump::default();
    a.step(&config, true, false, Fx::ZERO);
    b.step(&config, true, true, Fx::ZERO);
    let hash = |j: &Jump| {
        let mut h = StateHasher::new();
        h.write(j);
        h.finish()
    };
    assert_ne!(hash(&a), hash(&b));
    a.step(&config, false, false, Fx::ZERO);
    let mut c = a.clone();
    c.step(&config, false, false, Fx::ZERO);
    assert_ne!(hash(&a), hash(&c));

    let json = serde_json::to_string(&config).unwrap();
    assert!(json.contains(r#""jump_speed":524288"#), "{json}");
    let back: JumpConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(back, config);
    let partial: JumpConfig = serde_json::from_str(r#"{"coyote_ticks":3}"#).unwrap();
    assert_eq!(partial.coyote_ticks, 3);
    assert_eq!(partial.buffer_ticks, JumpConfig::default().buffer_ticks);
    assert!(serde_json::from_str::<JumpConfig>(r#"{"coyote":3}"#).is_err());
}
