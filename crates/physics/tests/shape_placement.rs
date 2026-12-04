//! Fixed-point rotation and collider placement rules for the collision kernel.

use physics::*;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

/// A vector from raw Q16.16 components, for exact halves and eighth-of-a-turn values.
fn p(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx(x), Fx(y))
}

fn quarter() -> Angle {
    Angle(1 << 30)
}

fn half() -> Fx {
    Fx::ONE.div(Fx::from_int(2))
}

fn near(value: Fx, expected: Fx, tolerance: i32) -> bool {
    value.raw().abs_diff(expected.raw()) <= tolerance as u32
}

#[test]
fn quarter_turns_are_exact() {
    assert_eq!(sin(Angle(0)), Fx::ZERO);
    assert_eq!(cos(Angle(0)), Fx::ONE);
    assert_eq!(sin(quarter()), Fx::ONE);
    assert_eq!(cos(quarter()), Fx::ZERO);
    assert_eq!(sin(quarter().wrapping_add(quarter())), Fx::ZERO);
    assert_eq!(cos(quarter().wrapping_add(quarter())), Fx::ONE.neg());
    let three = quarter().wrapping_add(quarter()).wrapping_add(quarter());
    assert_eq!(sin(three), Fx::ONE.neg());
    assert_eq!(cos(three), Fx::ZERO);
}

#[test]
fn sines_and_cosines_follow_the_turn() {
    let eighth = Angle(1 << 29);
    let (s, c) = sin_cos(eighth);
    assert!(near(s, Fx(46_341), 2), "{s:?}");
    assert!(near(c, Fx(46_341), 2), "{c:?}");
    let twelfth = Angle(357_913_941);
    assert!(near(sin(twelfth), half(), 4), "{}", sin(twelfth).raw());
    // Wrapping past half a turn keeps sine odd and cosine even.
    let angle = Angle(700_000_123);
    let opposite = Angle(0u32.wrapping_sub(angle.0));
    assert_eq!(sin(opposite), sin(angle).neg());
    assert_eq!(cos(opposite), cos(angle));
    let unit = s.mul(s).add(c.mul(c));
    assert!(near(unit, Fx::ONE, 8), "{unit:?}");
}

#[test]
fn rotation_turns_vectors_counterclockwise() {
    let (s, c) = sin_cos(quarter());
    assert_eq!(rotate(v(1, 0), s, c), v(0, 1));
    assert_eq!(rotate(v(0, 1), s, c), v(-1, 0));
    let (s, c) = sin_cos(Angle(1 << 29));
    let turned = rotate(v(1, 0), s, c);
    assert_eq!(turned.x, turned.y);
    assert!(near(turned.x, Fx(46_341), 2));
    assert_eq!(rotate(Vec2Fx::ZERO, s, c), Vec2Fx::ZERO);
}

#[test]
fn circles_and_boxes_rotate_their_offsets_and_axes() {
    let circle = ConvexShape::Circle { radius: half() };
    let local = LocalPose {
        offset: v(2, 0),
        rotation: Angle(0),
    };
    let placed = place_shape(&circle, v(10, 0), quarter(), local);
    assert_eq!(placed.core(), &[v(10, 2)]);
    assert_eq!(placed.radius(), half());
    assert_eq!(placed.center(), v(10, 2));

    let shape = ConvexShape::Box {
        half_extents: Vec2Fx::new(Fx::ONE, half()),
    };
    let placed = place_shape(&shape, v(10, 0), quarter(), local);
    assert_eq!(
        placed.core(),
        &[
            p(688_128, 65_536),
            p(688_128, 196_608),
            p(622_592, 196_608),
            p(622_592, 65_536),
        ]
    );
    let plain = place_shape(&shape, v(10, 0), quarter(), LocalPose::default());
    assert_eq!(
        plain.core(),
        &[
            p(688_128, -65_536),
            p(688_128, 65_536),
            p(622_592, 65_536),
            p(622_592, -65_536),
        ]
    );
    assert_eq!(plain.center(), v(10, 0));
}

#[test]
fn aabbs_keep_world_axes_and_unrotated_offsets() {
    let shape = ConvexShape::Aabb {
        half_extents: Vec2Fx::new(Fx::ONE, half()),
    };
    let local = LocalPose {
        offset: v(2, 0),
        rotation: Angle(0),
    };
    let placed = place_shape(&shape, v(10, 0), quarter(), local);
    assert_eq!(
        placed.core(),
        &[
            p(720_896, -32_768),
            p(851_968, -32_768),
            p(851_968, 32_768),
            p(720_896, 32_768),
        ]
    );
    let shifted = placed.translate(v(1, -1));
    assert_eq!(
        shifted.core(),
        &[
            p(786_432, -98_304),
            p(917_504, -98_304),
            p(917_504, -32_768),
            p(786_432, -32_768),
        ]
    );
    assert_eq!(shifted.radius(), Fx::ZERO);
}

#[test]
fn polygons_and_capsules_follow_the_owner_rotation() {
    let polygon = ConvexShape::Polygon {
        vertices: vec![v(0, 0), v(1, 0), v(0, 1)],
    };
    let placed = place_shape(&polygon, Vec2Fx::ZERO, quarter(), LocalPose::default());
    assert_eq!(placed.core(), &[v(0, 0), v(0, 1), v(-1, 0)]);
    let capsule = ConvexShape::Capsule {
        half_segment: Fx::ONE,
        radius: half(),
    };
    let placed = place_shape(&capsule, v(2, 0), quarter(), LocalPose::default());
    assert_eq!(placed.core(), &[v(3, 0), v(1, 0)]);
    assert_eq!(placed.radius(), half());
    let local = LocalPose {
        offset: v(0, 1),
        rotation: quarter(),
    };
    let placed = place_shape(&capsule, v(2, 0), quarter(), local);
    assert_eq!(placed.core(), &[v(1, 1), v(1, -1)]);
}
