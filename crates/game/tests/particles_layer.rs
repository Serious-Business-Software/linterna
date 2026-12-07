//! Particles draw on a chosen layer and as pixel-snapped squares for pixel art, while the default stays a smooth
//! circle on layer 0 and the shape and layer stay out of the simulation hash.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::particles::{Emitter, EmitterConfig, ParticleShape};
use game::{Color, DrawItem, DrawList, FillShape, Rgba, StateHasher};

fn at(x: &str, y: &str) -> WorldPos {
    WorldPos::from_units(Fx::parse(x).unwrap(), Fx::parse(y).unwrap())
}

fn still(size: &str) -> EmitterConfig {
    EmitterConfig {
        spawn_rate: "0".into(),
        lifetime: [100, 100],
        speed: ["0".into(), "0".into()],
        spread: "0".into(),
        gravity: ["0".into(), "0".into()],
        drag: "1".into(),
        size: [size.into(), size.into()],
        colors: vec![Color::Orange],
        cap: 4,
        ..EmitterConfig::default()
    }
}

fn drawn(config: EmitterConfig, position: WorldPos) -> Vec<DrawItem> {
    let mut emitter = Emitter::new(config, position).unwrap();
    emitter.burst(1);
    emitter.tick(1, 0, 0);
    let mut out = DrawList::default();
    emitter.draw(&mut out, 10);
    out.items()
        .iter()
        .map(|(_, _, item)| item.clone())
        .collect()
}

#[test]
fn the_default_is_a_circle_on_layer_zero() {
    let items = drawn(still("0.25"), at("1", "1"));
    assert!(matches!(items[..], [DrawItem::Circle { .. }]));
}

#[test]
fn a_layered_circle_is_a_smooth_fill_on_that_layer() {
    let mut config = still("0.25");
    config.layer = 7;
    let items = drawn(config, at("1", "1"));
    let [
        DrawItem::Fill {
            center,
            half,
            shape,
            color,
            layer,
        },
    ] = &items[..]
    else {
        panic!("{items:?}");
    };
    assert_eq!(*center, at("1", "1"));
    assert_eq!(
        *half,
        Vec2Fx::new(Fx::parse("0.25").unwrap(), Fx::parse("0.25").unwrap())
    );
    assert_eq!(*shape, FillShape::Ellipse);
    assert_eq!(*color, Rgba::from(Color::Orange));
    assert_eq!(*layer, 7);
}

#[test]
fn squares_snap_their_size_and_edges_to_the_pixel_grid() {
    let mut config = still("0.1");
    config.shape = ParticleShape::Square;
    config.pixel = "0.0625".into();
    config.layer = -3;
    let items = drawn(config, at("2.03", "5.5"));
    let [
        DrawItem::Fill {
            center,
            half,
            shape,
            layer,
            ..
        },
    ] = &items[..]
    else {
        panic!("{items:?}");
    };
    assert_eq!(*shape, FillShape::Rect);
    assert_eq!(*layer, -3);
    // 0.2 wide rounds to three sixteenths; the left edge lands on a sixteenth.
    assert_eq!(half.x, Fx::parse("0.09375").unwrap());
    assert_eq!(half.x, half.y);
    let pixel = i64::from(Fx::parse("0.0625").unwrap().raw());
    for axis in 0..2 {
        let left = i64::from(center.local[axis].raw()) - i64::from(half.x.raw());
        assert_eq!(left % pixel, 0, "axis {axis}: {center:?}");
    }
    let x = center.local[0].raw() - Fx::parse("2.03").unwrap().raw();
    assert!(x.abs() <= Fx::parse("0.0625").unwrap().raw());
}

#[test]
fn a_tiny_square_is_still_one_pixel_and_smooth_squares_keep_their_size() {
    let mut config = still("0.001");
    config.shape = ParticleShape::Square;
    config.pixel = "0.125".into();
    let items = drawn(config.clone(), at("0", "0"));
    let DrawItem::Fill { half, .. } = &items[0] else {
        panic!("{items:?}");
    };
    assert_eq!(half.x, Fx::parse("0.0625").unwrap());
    config.pixel = "0".into();
    config.size = ["0.3".into(), "0.3".into()];
    let items = drawn(config, at("4.01", "0"));
    let DrawItem::Fill { half, center, .. } = &items[0] else {
        panic!("{items:?}");
    };
    assert_eq!(half.x, Fx::parse("0.3").unwrap());
    assert_eq!(*center, at("4.01", "0"));
}

#[test]
fn shape_layer_and_pixel_are_presentation_only() {
    let hash = |config: EmitterConfig| {
        let mut emitter = Emitter::new(config, at("0", "0")).unwrap();
        emitter.burst(2);
        emitter.tick(1, 0, 0);
        let mut h = StateHasher::new();
        emitter.hash(&mut h);
        h.finish()
    };
    let mut pixel_art = still("0.25");
    pixel_art.shape = ParticleShape::Square;
    pixel_art.layer = 4;
    pixel_art.pixel = "0.0625".into();
    assert_eq!(hash(still("0.25")), hash(pixel_art));
    let mut bad = still("0.25");
    bad.pixel = "-1".into();
    assert!(bad.validate().is_err());
    let parsed: EmitterConfig =
        serde_json::from_str(r#"{"shape":"square","layer":2,"pixel":"0.5"}"#).unwrap();
    assert_eq!(parsed.shape, ParticleShape::Square);
}
