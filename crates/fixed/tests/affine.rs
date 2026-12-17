//! Skeletal animation contract test 1, first half (rules 6, 7): `Affine` composes as scale, shear, rotate,
//! translate, and saturates.

use fixed::{Affine, Angle, Fx, Sat, Vec2Fx};

fn fx(n: i32) -> Fx {
    Fx::from_int(n)
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(fx(x), fx(y))
}

fn m(a: i32, b: i32, c: i32, d: i32, tx: i32, ty: i32) -> Affine {
    Affine {
        a: fx(a),
        b: fx(b),
        c: fx(c),
        d: fx(d),
        tx: fx(tx),
        ty: fx(ty),
    }
}

const Q: Angle = Angle::QUARTER_TURN;
const Z: Angle = Angle::ZERO;

#[test]
fn from_parts_matches_hand_worked_matrices() {
    assert_eq!(
        Affine::from_parts(Vec2Fx::ZERO, Z, v(1, 1), [Z, Z]),
        Affine::IDENTITY
    );
    // Scale (2, 3), then a quarter turn: x axis to (0, 2), y axis to (-3, 0).
    assert_eq!(
        Affine::from_parts(v(3, 4), Q, v(2, 3), [Z, Z]),
        m(0, -3, 2, 0, 3, 4)
    );
    // Half a turn with a reflection in x.
    assert_eq!(
        Affine::from_parts(Vec2Fx::ZERO, Angle::HALF_TURN, v(-1, 1), [Z, Z]),
        m(1, 0, 0, -1, 0, 0)
    );
    // Shear turns the x axis by a quarter turn and leaves the y axis.
    assert_eq!(
        Affine::from_parts(Vec2Fx::ZERO, Z, v(2, 1), [Q, Z]),
        m(0, 0, 2, 1, 0, 0)
    );
    // Shear of the y axis by a quarter turn, then a quarter turn of both: x axis to (0, 1), y axis to (0, -1).
    assert_eq!(
        Affine::from_parts(v(1, 0), Q, v(1, 1), [Z, Q]),
        m(0, 0, 1, -1, 1, 0)
    );
}

#[test]
fn then_composes_parent_after_child() {
    let parent = m(0, -1, 1, 0, 10, 0);
    let child = m(2, 0, 0, 3, 1, 2);
    let world = parent.then(child);
    assert_eq!(world, m(0, -3, 2, 0, 8, 1));
    assert_eq!(world.apply(v(1, 1)), parent.apply(child.apply(v(1, 1))));
    let third = m(1, 1, 0, 1, -4, 5);
    assert_eq!(
        parent.then(child).then(third),
        parent.then(child.then(third))
    );
    assert_eq!(Affine::IDENTITY.then(child), child);
    assert_eq!(child.then(Affine::IDENTITY), child);
    assert_eq!(world.apply_vector(v(1, 0)), v(0, 2));
}

#[test]
fn inverse_round_trips() {
    let scale = Affine::from_parts(v(1, 1), Z, v(2, 4), [Z, Z]);
    let half = Fx(32768);
    let quarter = Fx(16384);
    let expected = Affine {
        a: half,
        b: Fx::ZERO,
        c: Fx::ZERO,
        d: quarter,
        tx: Fx(-32768),
        ty: Fx(-16384),
    };
    assert_eq!(scale.inverse(), Some(expected));
    assert_eq!(scale.inverse().and_then(Affine::inverse), Some(scale));
    let turned = m(0, -1, 1, 0, 7, -3);
    let inv = turned.inverse().expect("invertible");
    assert_eq!(turned.then(inv), Affine::IDENTITY);
    assert_eq!(inv.apply(turned.apply(v(5, 6))), v(5, 6));
    let skew = Affine::from_parts(
        v(3, -2),
        Angle::from_degrees(30),
        Vec2Fx::new(Fx(98_304), Fx(45_000)),
        [Z, Z],
    );
    let near = skew.then(skew.inverse().expect("invertible"));
    let id = Affine::IDENTITY;
    for (x, y) in [
        (near.a, id.a),
        (near.b, id.b),
        (near.c, id.c),
        (near.d, id.d),
        (near.tx, id.tx),
        (near.ty, id.ty),
    ] {
        assert!((x.raw() - y.raw()).abs() <= 2, "{x:?} vs {y:?}");
    }
    assert_eq!(m(1, 2, 2, 4, 0, 0).inverse(), None);
    assert_eq!(
        Affine {
            a: Fx::ZERO,
            ..Affine::IDENTITY
        }
        .inverse(),
        None
    );
}

#[test]
fn overflowing_products_saturate_and_count() {
    let big = m(30000, 0, 0, 30000, 0, 0);
    let mut sat = Sat::default();
    let world = big.then_c(big, &mut sat);
    assert_eq!(world.a, Fx(i32::MAX));
    assert_eq!(world.d, Fx(i32::MAX));
    assert_eq!(sat, Sat(2));
    let neg = m(-30000, 0, 0, 1, 0, 0);
    assert_eq!(neg.then(big).a, Fx(i32::MIN));
    let mut sat = Sat::default();
    assert_eq!(
        big.apply_c(v(2, -2), &mut sat),
        Vec2Fx::new(Fx(i32::MAX), Fx(i32::MIN))
    );
    assert_eq!(sat, Sat(2));
    let far = m(1, 0, 0, 1, 30000, 0);
    assert_eq!(far.apply(v(30000, 0)).x, Fx(i32::MAX));
    let mut sat = Sat::default();
    let scaled = Affine::from_parts_c(Vec2Fx::ZERO, Z, v(30000, 1), [Z, Z], &mut sat);
    assert_eq!(scaled.a, fx(30000));
    assert_eq!(sat, Sat(0));
}
