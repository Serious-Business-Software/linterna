//! Review fix for skeletal animation rule 7: `Affine` sums two products in `i128`, so extreme entries saturate to
//! the right sign, count once and never panic.

use fixed::{Affine, Fx, Sat, Vec2Fx};

fn all(v: i32) -> Affine {
    Affine {
        a: Fx(v),
        b: Fx(v),
        c: Fx(v),
        d: Fx(v),
        tx: Fx(v),
        ty: Fx(v),
    }
}

#[test]
fn minimum_entries_saturate_positive_and_count_once() {
    let m = all(i32::MIN);
    let p = Vec2Fx::new(Fx(i32::MIN), Fx(i32::MIN));
    let mut sat = Sat::default();
    assert_eq!(
        m.apply_vector_c(p, &mut sat),
        Vec2Fx::new(Fx(i32::MAX), Fx(i32::MAX))
    );
    assert_eq!(sat, Sat(2));
    let mut sat = Sat::default();
    assert_eq!(
        m.apply_c(p, &mut sat),
        Vec2Fx::new(Fx(i32::MAX), Fx(i32::MAX))
    );
    assert_eq!(sat, Sat(2));
    let mut sat = Sat::default();
    let product = m.then_c(m, &mut sat);
    assert_eq!(product.a, Fx(i32::MAX));
    assert_eq!(product.d, Fx(i32::MAX));
    assert_eq!(sat, Sat(6));
}

#[test]
fn maximum_entries_saturate_and_count_once() {
    let m = all(i32::MAX);
    let mut sat = Sat::default();
    let p = m.apply_c(Vec2Fx::new(Fx(i32::MAX), Fx(i32::MAX)), &mut sat);
    assert_eq!(p, Vec2Fx::new(Fx(i32::MAX), Fx(i32::MAX)));
    assert_eq!(sat, Sat(2));
}

#[test]
fn a_tiny_determinant_inverse_counts_each_clamped_entry_once() {
    let m = Affine {
        a: Fx(1),
        b: Fx(0),
        c: Fx(0),
        d: Fx(1),
        tx: Fx(i32::MAX),
        ty: Fx(i32::MIN),
    };
    let mut sat = Sat::default();
    let inv = m.inverse_c(&mut sat).expect("invertible");
    assert_eq!(inv.a, Fx(i32::MAX));
    assert_eq!(inv.d, Fx(i32::MAX));
    assert_eq!(inv.tx, Fx(i32::MIN));
    assert_eq!(inv.ty, Fx(i32::MAX));
    assert_eq!(sat, Sat(4));
}
