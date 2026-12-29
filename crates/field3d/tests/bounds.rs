//! A shape's box holds everything solid.

use field3d::Shape3;
use fixed::{Aabb3, Angle, Fx, QuatFx, Rng, Vec3Fx};

fn m(v: i32) -> Fx {
    Fx::from_int(v)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(m(x), m(y), m(z))
}

fn bounds(min: Vec3Fx, max: Vec3Fx) -> Option<Aabb3> {
    Some(Aabb3 { min, max })
}

#[test]
fn solids_know_their_box() {
    assert_eq!(
        Shape3::ball(m(2)).at(v(1, 2, 3)).bounds(),
        bounds(v(-1, 0, 1), v(3, 4, 5))
    );
    assert_eq!(
        Shape3::block(v(1, 2, 3), m(1)).bounds(),
        bounds(v(-1, -2, -3), v(1, 2, 3))
    );
    let line = Shape3::capsule(v(5, 0, 0), v(1, 7, 0), m(1));
    assert_eq!(line.bounds(), bounds(v(0, -1, -1), v(6, 8, 1)));
    assert_eq!(Shape3::ground(m(9)).bounds(), None, "ground has no end");
}

#[test]
fn joins_keep_what_can_be_solid() {
    let (ball, ground) = (Shape3::ball(m(2)), Shape3::ground(Fx::ZERO));
    let sharp = Fx::ZERO;
    assert_eq!(ball.clone().union(ground.clone(), sharp).bounds(), None);
    assert_eq!(ground.clone().subtract(ball.clone(), sharp).bounds(), None);
    assert_eq!(
        ball.clone().subtract(ground.clone(), sharp).bounds(),
        ball.bounds()
    );
    assert_eq!(
        ground.intersect(ball.clone(), sharp).bounds(),
        ball.bounds()
    );
    let end = Vec3Fx::splat(Fx(i32::MAX));
    let far = Shape3::ball(m(2)).at(end).bounds().unwrap();
    assert_eq!(far.max, end, "stops at the largest number");
}

#[test]
fn nothing_solid_is_outside_the_box() {
    let mut r = Rng::new(21);
    let mut inside = 0;
    for _ in 0..400 {
        let mut at = |most: i32| [0; 3].map(|_| Fx(r.range(-most, most)));
        let mut point = |most: i32| {
            let [x, y, z] = at(most);
            Vec3Fx::new(x, y, z)
        };
        let (a, b, half, tests) = (
            point(4 << 16),
            point(4 << 16),
            point(3 << 16),
            [0; 200].map(|_| point(8 << 16)),
        );
        let half = Vec3Fx::new(half.x.abs(), half.y.abs(), half.z.abs());
        let turn = QuatFx::from_axis_angle(a, Angle(r.next_u32()));
        let blend = Fx(r.range(0, 3 << 16));
        let shape = Shape3::block(half, Fx(half.x.0 / 4))
            .turned(turn)
            .at(a)
            .union(Shape3::capsule(a, b, Fx(half.y.0 / 2)), blend)
            .turned(turn)
            .subtract(Shape3::ball(half.z).at(b), blend);
        let Aabb3 { min, max } = shape.bounds().unwrap();
        for p in tests {
            if shape.distance(p) < Fx::ZERO {
                inside += 1;
                let held = min.x <= p.x
                    && min.y <= p.y
                    && min.z <= p.z
                    && p.x <= max.x
                    && p.y <= max.y
                    && p.z <= max.z;
                assert!(
                    held,
                    "{shape:?} is solid at {p:?}, outside {min:?} to {max:?}"
                );
            }
        }
    }
    assert!(inside > 200, "only {inside} points were inside a shape");
}
