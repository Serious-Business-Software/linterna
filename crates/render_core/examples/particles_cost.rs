//! What about 10,000 particles in 3D cost: `cargo run --release -p render_core --features d3 --example particles_cost`.

use fixed::{Angle, Fx, Vec3Fx, WorldPos3};
use game::d3::{Camera3d, DrawList3d, Emitter3d, Emitter3dConfig, ParticleBlend3d, Projection3d};
use render_core::frame3d::build_frames_3d;
use std::time::Instant;

const TICKS: u32 = 600;

fn drawn(emitter: &Emitter3d) -> DrawList3d {
    let mut list = DrawList3d::new();
    let eye = WorldPos3::from_units(Fx::ZERO, Fx::from_int(2), Fx::from_int(12));
    list.set_camera(Camera3d::look_at(
        eye,
        WorldPos3::ORIGIN,
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(100),
        },
    ));
    emitter.draw(&mut list, 1);
    list
}

/// The middle time of `runs`, in milliseconds.
fn middle(mut runs: Vec<f64>) -> f64 {
    runs.sort_by(f64::total_cmp);
    runs[runs.len() / 2] * 1000.0
}

fn measure(name: &str, change: impl Fn(&mut Emitter3dConfig)) {
    let mut config = Emitter3dConfig {
        spawn_rate: "100".into(),
        lifetime: [100, 100],
        spread: "1".into(),
        gravity: ["0".into(), "-0.001".into(), "0".into()],
        drag: "0.99".into(),
        cap: 12_000,
        ..Emitter3dConfig::default()
    };
    change(&mut config);
    let mut emitter = Emitter3d::new(&config, WorldPos3::ORIGIN).unwrap();
    for tick in 0..200 {
        emitter.tick(1, tick, 0);
    }
    let (mut ticks, mut lists, mut frames) = (Vec::new(), Vec::new(), Vec::new());
    let (mut before, mut out) = (drawn(&emitter), Vec::new());
    for tick in 200..200 + TICKS {
        let start = Instant::now();
        emitter.tick(1, tick, 0);
        ticks.push(start.elapsed().as_secs_f64());
        let start = Instant::now();
        let now = drawn(&emitter);
        lists.push(start.elapsed().as_secs_f64());
        let start = Instant::now();
        out.clear();
        for frame in build_frames_3d(&before, &now, 0.5, [1280, 720]) {
            for batch in &frame.particles {
                batch.instances([&before, &now], [0.0, 0.16, 0.99], 1.0, &mut out);
            }
        }
        frames.push(start.elapsed().as_secs_f64());
        before = now;
    }
    println!(
        "{name}: {} particles, tick {:.3} ms, draw_3d {:.3} ms, frame {:.3} ms",
        emitter.len(),
        middle(ticks),
        middle(lists),
        middle(frames)
    );
}

fn main() {
    measure("plain, additive", |c| c.blend = ParticleBlend3d::Add);
    measure("plain, sorted", |_| {});
    measure("turbulence and swirl, sorted", |c| {
        c.turbulence = "0.001".into();
        c.swirl = "1".into();
    });
}
