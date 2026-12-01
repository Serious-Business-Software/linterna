use fixed::{Aabb, Fx, Vec2Fx, circle_vs_aabb, circle_vs_circle};

fn units(n: i32) -> Fx {
    Fx::from_int(n)
}

#[test]
fn circles_whose_raw_difference_wraps_to_exactly_the_reach_do_not_touch() {
    // 65534 units apart: the raw difference wraps to -2 units, which equals the combined radius.
    let a = Vec2Fx::new(units(-32767), Fx::ZERO);
    let b = Vec2Fx::new(units(32767), Fx::ZERO);
    assert_eq!(circle_vs_circle(a, Fx::ONE, b, Fx::ONE), None);
    assert_eq!(circle_vs_circle(b, Fx::ONE, a, Fx::ONE), None);
    let up = Vec2Fx::new(Fx::ZERO, units(-32767));
    let down = Vec2Fx::new(Fx::ZERO, units(32767));
    assert_eq!(circle_vs_circle(up, Fx::ONE, down, Fx::ONE), None);
}

#[test]
fn an_extreme_circle_does_not_touch_a_box_across_the_whole_range() {
    let c = Vec2Fx::new(Fx(i32::MIN), Fx(i32::MIN));
    let far = Aabb {
        min: Vec2Fx::new(Fx(i32::MAX - 65536), Fx(i32::MAX - 65536)),
        max: Vec2Fx::new(Fx(i32::MAX), Fx(i32::MAX)),
    };
    assert_eq!(circle_vs_aabb(c, Fx::ONE, &far), None);
    // The wrapped difference would be about -1 raw unit, well inside the radius.
    let c2 = Vec2Fx::new(Fx(i32::MIN), Fx::ZERO);
    let edge = Aabb {
        min: Vec2Fx::new(Fx(i32::MAX - 10), Fx(-5)),
        max: Vec2Fx::new(Fx(i32::MAX), Fx(5)),
    };
    assert_eq!(circle_vs_aabb(c2, Fx::ONE, &edge), None);
}
