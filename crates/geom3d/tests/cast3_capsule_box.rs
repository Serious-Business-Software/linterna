use fixed::{Fx, QuatFx, Vec3Fx};
use geom3d::{Convex3, cast_convex3};

#[test]
fn capsule_casts_onto_wide_box_do_not_exhaust_simplex_or_stall() {
    let cap = Convex3::CapsuleY {
        half_height: Fx::ratio(1, 2),
        radius: Fx::ratio(2, 5),
    };
    let box3 = Convex3::Box3 {
        half_extents: Vec3Fx::new(Fx::ratio(3, 2), Fx::ratio(1, 8), Fx::from_int(3)),
    };
    let box_pos = Vec3Fx::new(Fx::from_int(3), Fx::ratio(1, 8), Fx::ZERO);

    let horiz = cast_convex3(
        &cap,
        Vec3Fx::new(Fx(68_810), Fx(60_292), Fx::ZERO),
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx(9_830), Fx::ZERO, Fx::ZERO),
        &box3,
        box_pos,
        QuatFx::IDENTITY,
    )
    .expect("horizontal capsule cast into wide box must hit");
    assert!(horiz.fraction > Fx::ZERO && horiz.fraction < Fx::ONE);
    assert!(horiz.normal.x < Fx::ZERO);

    let vert_edge = cast_convex3(
        &cap,
        Vec3Fx::new(Fx(101_604), Fx(75_461), Fx(-2)),
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::ZERO, Fx(-6_554), Fx::ZERO),
        &box3,
        box_pos,
        QuatFx::IDENTITY,
    )
    .expect("vertical capsule cast near wide box edge must hit");
    assert!(vert_edge.fraction > Fx::ZERO && vert_edge.fraction < Fx::ONE);
    assert!(vert_edge.normal.y > Fx::ratio(9, 10));

    let vert_top = cast_convex3(
        &cap,
        Vec3Fx::new(Fx(107_882), Fx(76_059), Fx::ZERO),
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::ZERO, Fx(-6_554), Fx::ZERO),
        &box3,
        box_pos,
        QuatFx::IDENTITY,
    )
    .expect("vertical capsule cast onto wide box top face must hit");
    assert!(vert_top.fraction > Fx::ZERO && vert_top.fraction < Fx::ONE);
    assert!(vert_top.normal.y > Fx::ratio(99, 100));

    let miss = cast_convex3(
        &cap,
        Vec3Fx::new(Fx::ZERO, Fx::from_int(3), Fx::ZERO),
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::from_int(1), Fx::ZERO, Fx::ZERO),
        &box3,
        box_pos,
        QuatFx::IDENTITY,
    );
    assert!(miss.is_none());
}
