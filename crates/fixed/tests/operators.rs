//! Operators give the same bits as the named methods (F-74).

use fixed::{Fx, Vec2Fx, WorldPos};

fn fx(v: &str) -> Fx {
    Fx::parse(v).unwrap()
}

#[test]
fn fx_operators_match_the_named_methods() {
    let samples = [
        fx("1.5"),
        fx("-2.25"),
        fx("0.0"),
        fx("1000.125"),
        Fx(i32::MAX),
        Fx(i32::MIN),
        Fx(1),
    ];
    for &a in &samples {
        assert_eq!(-a, a.neg());
        for &b in &samples {
            assert_eq!(a + b, a.add(b));
            assert_eq!(a - b, a.sub(b));
            assert_eq!(a * b, a.mul(b));
            assert_eq!(a / b, a.div(b));
            let mut c = a;
            c += b;
            c -= b;
            c *= b;
            c /= b;
            assert_eq!(c, a.add(b).sub(b).mul(b).div(b));
        }
    }
    assert_eq!(fx("1.5") * fx("2.0"), fx("3.0"));
    assert_eq!(fx("3.0") / Fx(0), fx("3.0"));
}

#[test]
fn vector_operators_match_the_named_methods() {
    let a = Vec2Fx::new(fx("1.5"), fx("-4.0"));
    let b = Vec2Fx::new(fx("0.25"), fx("2.0"));
    assert_eq!(a + b, a.add(b));
    assert_eq!(a - b, a.sub(b));
    assert_eq!(a * fx("2.0"), a.scale(fx("2.0")));
    assert_eq!(-a, Vec2Fx::new(fx("-1.5"), fx("4.0")));
    let mut c = a;
    c += b;
    c -= b;
    c *= fx("0.5");
    assert_eq!(c, Vec2Fx::new(fx("0.75"), fx("-2.0")));
}

#[test]
fn positions_move_by_vectors_and_subtract_to_vectors() {
    let start = WorldPos::from_units(fx("10.0"), fx("-3.0"));
    let step = Vec2Fx::new(fx("2.5"), fx("1.0"));
    assert_eq!(start + step, start.offset(step));
    assert_eq!(start + step - step, start);
    assert_eq!((start + step) - start, step);
    let mut p = start;
    p += step;
    p -= step;
    assert_eq!(p, start);
    let far = WorldPos {
        chunk: [3, -2],
        local: [fx("7.0"), fx("1.0")],
    };
    assert_eq!(far - start, start.delta_to(far));
}
