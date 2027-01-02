use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::{Convex3, HeightField3};
use physics3d::*;

pub struct Frame {
    pub body: Pose3,
    pub wheels: [Pose3; 4],
    pub speed: Fx,
    pub tick: i32,
}

pub fn run(road: &str) -> (FixedPhysics3d, Vec<Frame>) {
    let mut w = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let rotation = QuatFx::from_axis_angle(
        Vec3Fx::X,
        Angle::from_degrees(if road == "Ramp" { 9 } else { 0 }),
    );
    let (shape, offset) = if road == "Height field" {
        let heights = (0..25)
            .flat_map(|row| {
                let h = (6 - (row - 11_i32).abs()).max(0);
                [Fx::ratio(h, 7); 9]
            })
            .collect();
        (
            ColliderShape3d::HeightField(
                HeightField3::new_positive_z(9, 25, Fx::ONE, heights).unwrap(),
            ),
            Vec3Fx::new(Fx::from_int(-4), Fx::ZERO, Fx::from_int(-12)),
        )
    } else {
        (
            ColliderShape3d::Convex(Convex3::Box3 {
                half_extents: Vec3Fx::new(Fx::from_int(4), Fx::ONE, Fx::from_int(12)),
            }),
            rotation.rotate(-Vec3Fx::Y),
        )
    };
    let floor = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::ORIGIN.offset(offset),
            rotation,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(Collider3dDef {
        body: floor,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape,
        filter: CollisionFilter {
            layers: 1,
            mask: u32::MAX,
        },
        friction: Fx::ONE,
        restitution: Fx::ZERO,
        is_sensor: false,
    })
    .unwrap();
    let car = Vehicle3d::default();
    let id = Vehicle3d::add_chassis(
        &mut w,
        Pose3 {
            position: WorldPos3::ORIGIN.offset(rotation.rotate(Vec3Fx::new(
                Fx::ZERO,
                Fx::ratio(7, 10),
                Fx::from_int(8),
            ))),
            rotation,
        },
    )
    .unwrap();
    let mut state = Vehicle3dState::default();
    let mut frames = Vec::new();
    for tick in 1..=135 {
        let input = Driver3d {
            throttle: Fx::ONE,
            ..Default::default()
        };
        let contacts = car.drive(&mut w, id, &mut state, input).unwrap();
        w.step();
        let body = w.body_state(id).unwrap();
        let at = WorldPos3::ORIGIN.delta_to(body.pose.position);
        assert!(
            at.x.abs() < Fx::ratio(1, 10) && body.velocity.angular.length() < Fx::from_int(3),
            "{road} {tick} {body:?}"
        );
        if tick <= 90 {
            assert!(
                contacts.iter().any(|s| s.ground == Some(floor)),
                "{road} {tick} {at:?}"
            );
        }
        if [1, 90, 135].contains(&tick) {
            frames.push(Frame {
                body: body.pose,
                wheels: car.wheel_poses(&w, id, &state, input.steer).unwrap(),
                speed: body.velocity.linear.length(),
                tick,
            });
        }
    }
    (w, frames)
}

fn screen(p: WorldPos3) -> (i32, i32) {
    let v = WorldPos3::ORIGIN.delta_to(p);
    (
        480 - ((v.z.raw() * 40) >> 16),
        162 - ((v.y.raw() * 40) >> 16),
    )
}

fn main() {
    println!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="960" height="720" viewBox="0 0 960 720" font-family="system-ui,sans-serif" fill="#152f40">
 <rect width="960" height="720" fill="#f5f8fa"/>"##
    );
    for (row, road) in ["Flat", "Ramp", "Height field"].into_iter().enumerate() {
        let (world, frames) = run(road);
        println!(
            r#"<g transform="translate(0 {})"><text x="26" y="34" font-weight="700" font-size="21">{road}</text>"#,
            240 * row
        );
        print!(r##"<path fill="#d8e7e6" stroke="#386f70" stroke-width="2" d="M 20 245"##);
        for i in -46..=46 {
            let origin = WorldPos3::from_units(Fx::ZERO, Fx::from_int(5), Fx::ratio(-i, 4));
            let hit = world
                .raycast(
                    origin,
                    -Vec3Fx::Y,
                    Fx::from_int(10),
                    Vehicle3d::default().road,
                )
                .unwrap();
            let (x, y) = screen(hit.point);
            print!(" L{x} {y}");
        }
        println!(r#" L940 245 Z"/>"#);
        for f in frames {
            let (cx, cy) = screen(f.body.position);
            print!(r##"<polygon fill="#ed7335" stroke="#903918" stroke-width="2" points=""##);
            for (z, y) in [
                (17, -2),
                (17, 2),
                (10, 3),
                (6, 8),
                (-6, 8),
                (-11, 3),
                (-17, 2),
                (-17, -2),
            ] {
                let local = Vec3Fx::new(Fx::ZERO, Fx::ratio(y, 10), Fx::ratio(z, 10));
                let (x, y) = screen(f.body.position.offset(f.body.rotation.rotate(local)));
                print!("{x},{y} ");
            }
            println!(r#""/>"#);
            for wheel in [f.wheels[0], f.wheels[2]] {
                let (x, y) = screen(wheel.position);
                let (a, b) = screen(
                    wheel
                        .position
                        .offset(wheel.rotation.rotate(Vec3Fx::Y.scale(Fx::ratio(1, 5)))),
                );
                println!(
                    r##"<circle cx="{x}" cy="{y}" r="14"/><circle cx="{x}" cy="{y}" r="9" fill="#a4bdca"/><path d="M{x} {y} L{a} {b}" stroke="#152f40" stroke-width="4"/>"##
                );
            }
            println!(
                r#"<text x="{cx}" y="{}" text-anchor="middle" font-size="15">Tick {} / {} m/s</text>"#,
                cy - 46,
                f.tick,
                (f.speed.raw() + 32768) >> 16
            );
        }
        println!("</g>");
    }
    println!("</svg>");
}
