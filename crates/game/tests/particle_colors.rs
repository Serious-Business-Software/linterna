//! CL contract test 8: particle colour stops. Stepwise stops are unchanged; `smooth_colors` interpolates each sRGB
//! byte and alpha between neighbouring stops by rule 4 exactly (integer arithmetic, rounding down, age 0 the first
//! stop and age `lifetime - 1` the last), drawing a stop itself where the blend lands on one; `smooth_colors` is
//! written only when set, so older configs read and write as before; and an emitter with RGBA stops saves and
//! restores identically.

use fixed::{Fx, WorldPos};
use game::particles::{Emitter, EmitterConfig};
use game::{Color, DrawItem, DrawList, Rgba};

const GREEN: Rgba = Rgba::new(0x3a, 0x7f, 0x20, 200);

fn origin() -> WorldPos {
    WorldPos::from_units(Fx::ZERO, Fx::ZERO)
}

/// Still particles of exactly `lifetime` ticks with `colors`, drawn as circles (layer 0, no sprite).
fn config(lifetime: u32, colors: Vec<Color>, smooth: bool) -> EmitterConfig {
    let text = |v: &str| v.to_string();
    let mut config = EmitterConfig {
        spawn_rate: text("0"),
        lifetime: [lifetime, lifetime],
        speed: [text("0"), text("0")],
        spread: text("0"),
        gravity: [text("0"), text("0")],
        drag: text("1"),
        size: [text("1"), text("1")],
        colors,
        cap: 4,
        ..EmitterConfig::default()
    };
    config.smooth_colors = smooth;
    config
}

/// The colour of one particle at each age from 0 to `lifetime - 1`.
fn colors_by_age(config: EmitterConfig) -> Vec<Color> {
    let lifetime = config.lifetime[0];
    let mut emitter = Emitter::new(config, origin()).unwrap();
    emitter.set_continuous(false);
    emitter.burst(1);
    let mut out = Vec::new();
    for tick in 0..lifetime {
        emitter.tick(7, tick, 1);
        let mut list = DrawList::default();
        emitter.draw(&mut list, 0);
        let DrawItem::Circle { color, .. } = list.items()[0].2 else {
            panic!("expected a circle");
        };
        out.push(color);
    }
    out
}

/// Rule 4 for one particle, as the contract writes it.
fn rule4(stops: &[Color], lifetime: u32, age: u32) -> Color {
    let n = stops.len() as u64;
    if n == 1 {
        return stops[0];
    }
    let l = u64::from(lifetime.saturating_sub(1).max(1));
    let p = u64::from(age).min(l) * (n - 1);
    let i = (p / l).min(n - 2);
    let t = p - i * l;
    if t == 0 {
        return stops[i as usize];
    }
    let (a, b) = (stops[i as usize].rgba(), stops[i as usize + 1].rgba());
    let mix = |x: u8, y: u8| ((u64::from(x) * (l - t) + u64::from(y) * t) / l) as u8;
    Color::Rgba(Rgba::new(
        mix(a.r, b.r),
        mix(a.g, b.g),
        mix(a.b, b.b),
        mix(a.a, b.a),
    ))
}

#[test]
fn stepwise_stops_are_unchanged() {
    let stops = vec![Color::Red, Color::Rgba(GREEN), Color::Blue];
    let got = colors_by_age(config(6, stops.clone(), false));
    // `floor(age * n / lifetime)`, as before.
    let want: Vec<Color> = (0..6).map(|age| stops[(age * 3 / 6) as usize]).collect();
    assert_eq!(got, want);
}

#[test]
fn smooth_stops_follow_rule_4_exactly() {
    for (lifetime, stops) in [
        (5, vec![Color::Red, Color::Rgba(GREEN), Color::Blue]),
        (9, vec![Color::Yellow, Color::Rgba(GREEN)]),
        (
            13,
            vec![
                Color::Rgba(GREEN),
                Color::White,
                Color::Clear,
                Color::Orange,
            ],
        ),
        (2, vec![Color::Red, Color::Blue]),
        (1, vec![Color::Red, Color::Blue]),
    ] {
        let got = colors_by_age(config(lifetime, stops.clone(), true));
        let want: Vec<Color> = (0..lifetime)
            .map(|age| rule4(&stops, lifetime, age))
            .collect();
        assert_eq!(got, want, "lifetime {lifetime}, stops {stops:?}");
    }
}

#[test]
fn smooth_stops_start_and_end_on_their_stops_and_keep_palette_stops() {
    let stops = vec![Color::Red, Color::Rgba(GREEN), Color::Blue];
    let got = colors_by_age(config(5, stops, true));
    assert_eq!(
        got[0],
        Color::Red,
        "age 0 is the first stop, still a palette colour"
    );
    assert_eq!(got[2], Color::Rgba(GREEN), "the middle stop itself");
    assert_eq!(
        got[4].rgba(),
        Color::Blue.rgba(),
        "the last age shows the last stop"
    );
    let red = Color::Red.rgba();
    let between = |x: u8, y: u8| (u16::from(x) + u16::from(y)) / 2;
    let Color::Rgba(c) = got[1] else {
        panic!("a blend is a custom colour: {:?}", got[1]);
    };
    assert_eq!(c.r as u16, between(red.r, GREEN.r));
    assert_eq!(c.a as u16, between(255, GREEN.a));
}

#[test]
fn one_smooth_stop_is_constant() {
    let got = colors_by_age(config(4, vec![Color::Rgba(GREEN)], true));
    assert_eq!(got, vec![Color::Rgba(GREEN); 4]);
}

#[test]
fn smooth_colors_is_written_only_when_set() {
    let plain = serde_json::to_value(config(5, vec![Color::Red], false)).unwrap();
    assert!(plain.get("smooth_colors").is_none(), "{plain}");
    let smooth = serde_json::to_value(config(5, vec![Color::Red], true)).unwrap();
    assert_eq!(smooth["smooth_colors"], true);
    let read: EmitterConfig = serde_json::from_value(smooth).unwrap();
    assert!(read.smooth_colors);
    let old: EmitterConfig = serde_json::from_value(plain).unwrap();
    assert!(!old.smooth_colors);
}

#[test]
fn an_emitter_with_rgba_stops_saves_and_restores_identically() {
    let stops = vec![
        Color::Red,
        Color::Rgba(GREEN),
        Color::Rgba(Rgba::rgb(1, 2, 3)),
    ];
    let mut config = config(20, stops, true);
    config.spawn_rate = "0.5".into();
    config.cap = 16;
    let mut emitter = Emitter::new(config, origin()).unwrap();
    for tick in 0..13 {
        emitter.tick(3, tick, 9);
    }
    let json = serde_json::to_string(&emitter).unwrap();
    assert!(json.contains("#3a7f20c8"), "{json}");
    let restored: Emitter = serde_json::from_str(&json).unwrap();
    assert_eq!(serde_json::to_string(&restored).unwrap(), json);
    let draw = |e: &Emitter| {
        let mut list = DrawList::default();
        e.draw(&mut list, 0);
        list.items().iter().map(|i| i.2.clone()).collect::<Vec<_>>()
    };
    assert_eq!(draw(&restored), draw(&emitter));
    assert!(restored.config().smooth_colors);
}
