use fixed::{Aabb, Fx, Vec2Fx, circle_vs_aabb, circle_vs_circle, reflect};
use proptest::prelude::*;

fn fx(units: &str) -> Fx {
    Fx::parse(units).unwrap()
}

fn v(x: &'static str, y: &'static str) -> Vec2Fx {
    Vec2Fx::new(fx(x), fx(y))
}

#[test]
fn circle_touching_a_box_face_gets_the_face_normal() {
    let b = Aabb {
        min: v("0.5", "-1"),
        max: v("2", "1"),
    };
    let c = circle_vs_aabb(v("0", "0"), fx("1"), &b).unwrap();
    assert_eq!(c.normal, v("-1", "0"));
    assert_eq!(c.depth, fx("0.5"));
    assert_eq!(circle_vs_aabb(v("-3", "0"), fx("1"), &b), None);
}

#[test]
fn a_centre_inside_the_box_uses_the_axis_of_least_penetration() {
    let b = Aabb::from_center(v("0", "0"), v("4", "1"));
    // Closest face is the top one (0.25 away), so the normal points up.
    let c = circle_vs_aabb(v("1", "0.75"), fx("0.5"), &b).unwrap();
    assert_eq!(c.normal, v("0", "1"));
    assert_eq!(c.depth, fx("0.75"));
    // Closest face is the left one.
    let c = circle_vs_aabb(v("-3.5", "0"), fx("0.5"), &b).unwrap();
    assert_eq!(c.normal, v("-1", "0"));
    assert_eq!(c.depth, fx("1"));
}

#[test]
fn circles_overlap_with_depth_and_coincident_centres_get_a_fixed_normal() {
    let c = circle_vs_circle(v("0", "0"), fx("1"), v("1.5", "0"), fx("1")).unwrap();
    assert_eq!(c.depth, fx("0.5"));
    assert_eq!(c.normal, v("-1", "0"));
    let c = circle_vs_circle(v("2", "2"), fx("1"), v("2", "2"), fx("1")).unwrap();
    assert_eq!(c.normal, v("1", "0"));
    assert_eq!(c.depth, fx("2"));
    assert_eq!(
        circle_vs_circle(v("0", "0"), fx("1"), v("3", "0"), fx("1")),
        None
    );
}

#[test]
fn reflect_flips_the_normal_component() {
    assert_eq!(reflect(v("1", "-1"), v("0", "1")), v("1", "1"));
}

#[test]
fn boxes_overlap_when_touching_and_contain_their_edges() {
    let a = Aabb::from_center(v("0", "0"), v("1", "1"));
    let b = Aabb::from_center(v("2", "0"), v("1", "1"));
    let c = Aabb::from_center(v("2.5", "0"), v("1", "1"));
    assert!(a.overlaps(&b));
    assert!(!a.overlaps(&c));
    assert!(a.contains(v("1", "1")));
    assert!(!a.contains(v("1.1", "0")));
}

fn coord() -> impl Strategy<Value = Fx> {
    (-64 * 65536i32..=64 * 65536).prop_map(Fx)
}
fn point() -> impl Strategy<Value = Vec2Fx> {
    (coord(), coord()).prop_map(|(x, y)| Vec2Fx::new(x, y))
}
fn radius() -> impl Strategy<Value = Fx> {
    (1i32..=8 * 65536).prop_map(Fx)
}
fn aabb() -> impl Strategy<Value = Aabb> {
    (point(), (1i32..=16 * 65536, 1i32..=16 * 65536))
        .prop_map(|(c, (hx, hy))| Aabb::from_center(c, Vec2Fx::new(Fx(hx), Fx(hy))))
}

fn assert_unit(n: Vec2Fx) {
    let len = n.length_raw() as i64;
    assert!((len - 65536).abs() <= 2, "length {len} for {n:?}");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn circle_box_contacts_are_sane(c in point(), r in radius(), b in aabb()) {
        if let Some(k) = circle_vs_aabb(c, r, &b) {
            prop_assert!(k.depth.0 >= 0);
            assert_unit(k.normal);
        }
    }

    #[test]
    fn circle_circle_contacts_are_sane_and_symmetric(a in point(), ra in radius(), b in point(), rb in radius()) {
        prop_assume!(a != b);
        let ab = circle_vs_circle(a, ra, b, rb);
        let ba = circle_vs_circle(b, rb, a, ra);
        prop_assert_eq!(ab.is_some(), ba.is_some());
        if let (Some(x), Some(y)) = (ab, ba) {
            prop_assert!(x.depth.0 >= 0);
            assert_unit(x.normal);
            prop_assert_eq!(x.depth, y.depth);
            prop_assert_eq!(x.normal, Vec2Fx::new(y.normal.x.neg(), y.normal.y.neg()));
        }
    }

    #[test]
    fn overlaps_is_symmetric(a in aabb(), b in aabb()) {
        prop_assert_eq!(a.overlaps(&b), b.overlaps(&a));
    }
}

#[test]
fn far_apart_shapes_never_wrap_into_phantom_contacts() {
    let units = |n: i32| Fx::from_int(n);
    let b = Aabb::from_center(
        Vec2Fx::new(units(25000), units(25000)),
        Vec2Fx::new(units(1), units(1)),
    );
    assert_eq!(circle_vs_aabb(Vec2Fx::ZERO, Fx::ONE, &b), None);
    // 60000 units apart: the raw difference (about 3.9e9) does not fit in i32 and would wrap.
    let lo = Vec2Fx::new(units(-30000), units(-30000));
    let hi = Vec2Fx::new(units(30000), units(30000));
    let hi_box = Aabb::from_center(hi, Vec2Fx::new(units(1), units(1)));
    assert_eq!(circle_vs_aabb(lo, Fx::ONE, &hi_box), None);
    assert_eq!(circle_vs_circle(lo, Fx::ONE, hi, Fx::ONE), None);
    assert_eq!(circle_vs_circle(hi, Fx::ONE, lo, Fx::ONE), None);
    let (min, max) = (Fx(i32::MIN), Fx(i32::MAX));
    let edge_a = Vec2Fx::new(min, Fx::ZERO);
    let edge_b = Vec2Fx::new(max, Fx::ZERO);
    assert_eq!(circle_vs_circle(edge_a, Fx::ONE, edge_b, Fx::ONE), None);
}

#[test]
fn huge_radii_do_not_overflow_the_normal() {
    // Reach near 2^32 raw makes the squared distance approach 2^64.
    let a = Vec2Fx::new(Fx(i32::MIN), Fx(i32::MIN));
    let k = circle_vs_circle(a, Fx(i32::MAX), Vec2Fx::ZERO, Fx(i32::MAX)).unwrap();
    assert!(k.depth.0 >= 0);
    assert_eq!(k.normal.x, k.normal.y);
    let k = circle_vs_circle(Vec2Fx::ZERO, Fx(i32::MAX), a, Fx(i32::MAX)).unwrap();
    assert!(k.depth.0 >= 0);
}

fn wide() -> impl Strategy<Value = Vec2Fx> {
    (any::<i32>(), any::<i32>()).prop_map(|(x, y)| Vec2Fx::new(Fx(x), Fx(y)))
}

fn dist_sq(a: Vec2Fx, b: Vec2Fx) -> i128 {
    let dx = a.x.0 as i128 - b.x.0 as i128;
    let dy = a.y.0 as i128 - b.y.0 as i128;
    dx * dx + dy * dy
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn full_range_circles_have_no_phantom_contacts(a in wide(), b in wide(), ra in 1i32..=i32::MAX, rb in 1i32..=i32::MAX) {
        let reach = ra as i128 + rb as i128;
        let hit = circle_vs_circle(a, Fx(ra), b, Fx(rb));
        if dist_sq(a, b) > reach * reach {
            prop_assert_eq!(hit, None);
        } else if let Some(k) = hit {
            prop_assert!(k.depth.0 >= 0);
        }
    }

    #[test]
    fn full_range_circle_box_has_no_phantom_contacts(c in wide(), r in 1i32..=i32::MAX, bc in wide(), hx in 1i32..=16 * 65536, hy in 1i32..=16 * 65536) {
        let b = Aabb {
            min: Vec2Fx::new(Fx(bc.x.0.saturating_sub(hx)), Fx(bc.y.0.saturating_sub(hy))),
            max: Vec2Fx::new(Fx(bc.x.0.saturating_add(hx)), Fx(bc.y.0.saturating_add(hy))),
        };
        let hit = circle_vs_aabb(c, Fx(r), &b);
        let nx = c.x.0.clamp(b.min.x.0, b.max.x.0);
        let ny = c.y.0.clamp(b.min.y.0, b.max.y.0);
        let (dx, dy) = (c.x.0 as i128 - nx as i128, c.y.0 as i128 - ny as i128);
        if dx * dx + dy * dy > (r as i128) * (r as i128) {
            prop_assert_eq!(hit, None);
        } else if let Some(k) = hit {
            prop_assert!(k.depth.0 >= 0);
        }
    }
}
