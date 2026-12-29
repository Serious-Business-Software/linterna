//! The basic solids: known distances, the rule that keeps skipping safe, and their form in a file.

use field3d::Shape3;
use fixed::{Fx, Rng, Vec3Fx};

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(m(x), m(y), m(z))
}

#[test]
fn a_ball_knows_its_distance() {
    let ball = Shape3::ball(m(5)).at(v(1, 2, 3));
    assert_eq!(ball.distance(v(1, 2, 3)), m(-5));
    assert_eq!(ball.distance(v(4, 6, 3)), Fx::ZERO);
    assert_eq!(ball.distance(v(7, 10, 3)), m(5));
}

#[test]
fn a_block_knows_its_faces_edges_and_corners() {
    let block = Shape3::block(v(3, 2, 4), Fx::ZERO);
    assert_eq!(block.distance(Vec3Fx::ZERO), m(-2), "the nearest face");
    assert_eq!(block.distance(v(0, 6, 0)), m(4), "over a face");
    assert_eq!(block.distance(v(6, 6, 0)), m(5), "off an edge");
    assert_eq!(block.distance(v(-5, -4, -5)), m(3), "off a corner");
}

#[test]
fn rounding_takes_corners_off_and_keeps_the_size() {
    let block = Shape3::block(v(3, 3, 3), m(1));
    assert_eq!(block.distance(v(3, 0, 0)), Fx::ZERO);
    assert!(block.distance(v(3, 3, 3)) > Fx::ratio(7, 10));
    let most = Shape3::block(v(2, 2, 2), m(9));
    assert_eq!(most, Shape3::block(v(2, 2, 2), m(2)), "at most a ball");
    assert_eq!(
        most.distance(v(0, 0, 5)),
        Shape3::ball(m(2)).distance(v(0, 0, 5))
    );
}

#[test]
fn a_capsule_follows_its_line() {
    let line = Shape3::capsule(v(-4, 1, 0), v(4, 1, 0), m(1));
    assert_eq!(line.distance(v(2, 1, 0)), m(-1));
    assert_eq!(line.distance(v(-3, 5, 0)), m(3), "beside the line");
    assert_eq!(line.distance(v(7, 5, 0)), m(4), "past its end");
    let dot = Shape3::capsule(v(1, 1, 1), v(1, 1, 1), m(2));
    assert_eq!(
        dot,
        Shape3::capsule(Vec3Fx::ZERO, Vec3Fx::ZERO, m(2)).at(v(1, 1, 1))
    );
    assert_eq!(
        dot.distance(v(1, 1, 4)),
        m(1),
        "a line without length is a ball"
    );
}

#[test]
fn ground_is_everything_below() {
    let ground = Shape3::ground(m(3)).at(v(9, 1, 9));
    assert_eq!(ground.distance(v(100, 4, -50)), Fx::ZERO);
    assert_eq!(ground.distance(v(0, -6, 0)), m(-10));
}

#[test]
fn sizes_below_zero_leave_nothing_solid() {
    assert_eq!(Shape3::ball(m(-3)).distance(Vec3Fx::ZERO), Fx::ZERO);
    assert_eq!(
        Shape3::block(v(-1, 2, 2), m(1)).distance(Vec3Fx::ZERO),
        Fx::ZERO
    );
}

fn solids(r: &mut Rng) -> [Shape3; 4] {
    let mut part = |most: i32| Fx(r.below(2 * most as u32) as i32 - most);
    let mut point = |most: i32| Vec3Fx::new(part(most), part(most), part(most));
    let (a, b, half, at) = (
        point(9 << 16),
        point(9 << 16),
        point(5 << 16),
        point(20 << 16),
    );
    let (radius, round) = (half.x.abs(), half.y.abs());
    let half = Vec3Fx::new(half.x.abs(), half.y.abs(), half.z.abs());
    [
        Shape3::ball(radius).at(at),
        Shape3::block(half, round).at(at),
        Shape3::capsule(a, b, radius).at(at),
        Shape3::ground(radius).at(at),
    ]
}

#[test]
fn no_solid_claims_to_be_farther_than_it_is() {
    let mut r = Rng::new(11);
    for _ in 0..4_000 {
        let shapes = solids(&mut r);
        let mut near = |c: Fx, most: u32| Fx(c.0 + r.below(2 * most) as i32 - most as i32);
        let [x, y, z] = [0; 3].map(|zero| near(Fx(zero), 40 << 16));
        let p = Vec3Fx::new(x, y, z);
        for reach in [3, 1 << 12, 8 << 16] {
            let q = Vec3Fx::new(near(p.x, reach), near(p.y, reach), near(p.z, reach));
            let moved = p.sub(q).length().0;
            for s in &shapes {
                let change = (s.distance(p).0 - s.distance(q).0).abs();
                assert!(
                    change <= moved + 4,
                    "{s:?} from {p:?} to {q:?}: {change} over {moved}"
                );
            }
        }
    }
}

#[test]
fn the_ends_of_the_number_range_are_safe() {
    let far = Vec3Fx::splat(Fx(i32::MIN));
    let end = Vec3Fx::splat(Fx(i32::MAX));
    for s in [
        Shape3::ball(Fx(i32::MAX)).at(end),
        Shape3::block(end, Fx(i32::MAX)).at(end),
        Shape3::capsule(far, end, Fx::ONE),
        Shape3::ground(Fx(i32::MAX)).at(end),
    ] {
        for p in [
            far,
            end,
            Vec3Fx::ZERO,
            Vec3Fx::new(Fx(i32::MIN), Fx::ZERO, Fx(i32::MAX)),
        ] {
            s.distance(p);
        }
    }
    assert_eq!(
        Shape3::ball(m(1)).at(end).distance(far),
        Fx(i32::MAX),
        "stops at the largest number"
    );
}

#[test]
fn a_shape_can_be_written_down() {
    let shape = Shape3::block(v(1, 2, 3), Fx::ratio(1, 2)).at(v(0, 5, 0));
    let text = serde_json::to_string(&shape).unwrap();
    assert_eq!(serde_json::from_str::<Shape3>(&text).unwrap(), shape);
    assert!(
        text.contains("[65536,131072,196608]"),
        "raw integers: {text}"
    );
    assert!(serde_json::from_str::<Shape3>(r#"{"at":[0,0,0],"solid":{"cube":{}}}"#).is_err());
}
