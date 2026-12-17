//! Skeletal animation contract test 1, second half: `Affine::rotation` and `scale` decompose an unsheared matrix
//! so `from_parts` rebuilds it, reflections included, and degrees round-trip.

use fixed::{Affine, Angle, Fx, Vec2Fx};

fn close(a: Affine, b: Affine, tol: i32) {
    for (x, y) in [
        (a.a, b.a),
        (a.b, b.b),
        (a.c, b.c),
        (a.d, b.d),
        (a.tx, b.tx),
        (a.ty, b.ty),
    ] {
        assert!((x.raw() - y.raw()).abs() <= tol, "{a:?} vs {b:?}");
    }
}

#[test]
fn rotation_and_scale_rebuild_unsheared_matrices() {
    let t = Vec2Fx::new(Fx::from_int(3), Fx(-12_345));
    let z = [Angle::ZERO; 2];
    let scales = [
        (98_304, 131_072),
        (-98_304, 131_072),
        (98_304, -131_072),
        (65_536, 65_536),
        (196_608, 32_768),
        (-65_536, -65_536),
    ];
    for degrees in [0, 17, 30, 90, 135, 180, 210, 271, 359] {
        for (sx, sy) in scales {
            let m = Affine::from_parts(
                t,
                Angle::from_degrees(degrees),
                Vec2Fx::new(Fx(sx), Fx(sy)),
                z,
            );
            let rebuilt = Affine::from_parts(t, m.rotation(), m.scale(), z);
            // Two raw units per whole unit of scale: `sin` and `cos` err by a few raw units, which the scale multiplies.
            let tol = 2 * (1 + (sx.abs().max(sy.abs()) >> 16));
            close(rebuilt, m, tol);
            if sx > 0 && sy > 0 {
                let got = m.scale();
                assert!(
                    (got.x.raw() - sx).abs() <= tol && (got.y.raw() - sy).abs() <= tol,
                    "{degrees}: {got:?}"
                );
            }
            assert_eq!(
                m.scale().y.signum(),
                (sx.signum() * sy.signum()),
                "a reflection's sign is on y"
            );
        }
    }
}

#[test]
fn exact_cases() {
    let quarter = Affine {
        a: Fx::ZERO,
        b: Fx(-131_072),
        c: Fx(131_072),
        d: Fx::ZERO,
        ..Affine::IDENTITY
    };
    assert_eq!(quarter.rotation(), Angle::QUARTER_TURN);
    assert_eq!(quarter.scale(), Vec2Fx::new(Fx(131_072), Fx(131_072)));
    let mirror = Affine {
        a: Fx(-65_536),
        ..Affine::IDENTITY
    };
    assert_eq!(mirror.rotation(), Angle::HALF_TURN);
    assert_eq!(mirror.scale(), Vec2Fx::new(Fx::ONE, Fx(-65_536)));
    let zero = Affine {
        a: Fx::ZERO,
        d: Fx::ZERO,
        ..Affine::IDENTITY
    };
    assert_eq!(zero.scale(), Vec2Fx::ZERO);
    let huge = Affine {
        a: Fx(i32::MAX),
        c: Fx(i32::MAX),
        ..Affine::IDENTITY
    };
    assert_eq!(huge.scale().x, Fx(i32::MAX), "saturates");
}

#[test]
fn degrees_round_trip() {
    for raw in [
        0, 1, -1, 65_536, -65_536, 5_898_240, -5_898_239, 11_796_480, 1_234_567, -9_999_999,
    ] {
        let back = Angle::from_degrees_fx(Fx(raw)).to_degrees_fx();
        assert!(
            (back.raw() - raw).abs() <= 1,
            "{raw} came back as {}",
            back.raw()
        );
    }
    for d in -359..=359 {
        assert_eq!(
            Angle::from_degrees_fx(Fx::from_int(d)),
            Angle::from_degrees(d)
        );
    }
    assert_eq!(
        Angle::from_degrees_fx(Fx::from_int(-180)).to_degrees_fx(),
        Fx::from_int(180)
    );
    assert_eq!(Angle::HALF_TURN.to_degrees_fx(), Fx::from_int(180));
    assert_eq!(Angle::from_degrees_fx(Fx::from_int(540)), Angle::HALF_TURN);
    assert_eq!(
        Angle::from_degrees_fx(Fx::from_int(-90)),
        Angle::THREE_QUARTER_TURNS
    );
    assert_eq!(Angle(1).to_degrees_fx(), Fx::ZERO);
    assert_eq!(
        Angle::THREE_QUARTER_TURNS.to_degrees_fx(),
        Fx::from_int(-90)
    );
}
