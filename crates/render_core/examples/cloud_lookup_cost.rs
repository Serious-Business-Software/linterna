use std::{hint::black_box, time::Instant};
fn measure<T>(label: &str, mut f: impl FnMut() -> T) {
    black_box(f());
    let mut times = [0u128; 9];
    for t in &mut times {
        let s = Instant::now();
        black_box(f());
        *t = s.elapsed().as_nanos();
    }
    times.sort_unstable();
    println!("{label} {} ns", times[4]);
}
use fixed::{Angle, Fx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, ParticleBlend3d, ParticleCloud3d, ParticleDraw3d,
    ParticleLook3d, Projection3d,
};
use render_core::frame3d::build_frames_3d;
fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

fn particle(serial: u64, offset: Vec3Fx) -> ParticleDraw3d {
    ParticleDraw3d {
        serial,
        offset,
        velocity: Vec3Fx::ZERO,
        width: Fx::ONE,
        angle: Angle(0),
        color: Rgba::new(255, 255, 255, 255),
        frame: 0,
        born: None,
    }
}

fn cloud(particles: Vec<ParticleDraw3d>) -> ParticleCloud3d {
    ParticleCloud3d {
        origin: WorldPos3::ORIGIN,
        stamp: 7,
        look: ParticleLook3d::Soft,
        sprite: None,
        stretch: Fx::ONE,
        blend: ParticleBlend3d::Alpha,
        lit: false,
        glow: Fx::ONE,
        soft_floor: None,
        particles,
    }
}

/// A list seen from `eye`, looking along negative z.
fn list(eye: Vec3Fx, cloud: ParticleCloud3d) -> DrawList3d {
    let eye = WorldPos3::ORIGIN.offset(eye);
    let mut list = DrawList3d::new();
    list.set_camera(Camera3d::look_at(
        eye,
        eye.offset(v(0, 0, -10)),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(100),
        },
    ));
    list.push(5, DrawItem3d::Particles { cloud });
    list
}
use game::Rgba;
fn main() {
    for n in [16, 256, 1024, 2048] {
        let build = |reverse: bool| {
            let mut l = list(Vec3Fx::ZERO, cloud(vec![particle(0, Vec3Fx::ZERO)]));
            for i in 1..n {
                l.push(
                    10 + if reverse { n - i } else { i },
                    DrawItem3d::Particles {
                        cloud: cloud((0..8).map(|j| particle(j, Vec3Fx::ZERO)).collect()),
                    },
                );
            }
            l
        };
        let a = build(false);
        let b = build(true);
        measure(&format!("frame{n}"), || {
            build_frames_3d(&a, &b, 0.5, [800, 600])
        });
    }
}
