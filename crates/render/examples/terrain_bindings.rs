//! Benchmark repeated terrain bindings, including boundaries between chunks and cull modes.
#[cfg(feature = "crowd-profile")]
mod bench {
    use fixed::{Fx, Vec3Fx, WorldPos3};
    use game::{Color, DrawList, d3::*};
    use render::{capture::Capturer, crowd_profile::take};
    use std::{hint::black_box, time::Instant};

    pub fn tiles(parts: u16, mixed: bool) -> DrawList3d {
        let mut list = DrawList3d::new();
        list.set_camera(Camera3d::look_at(
            WorldPos3::ORIGIN.offset(Vec3Fx::Y * Fx::from_int(80)),
            WorldPos3::ORIGIN,
            Vec3Fx::Z,
            Projection3d::Orthographic {
                half_height: Fx::from_int(34),
                near: Fx::ONE,
                far: Fx::from_int(100),
            },
        ));
        for id in 0..256 {
            let axis = |i: i32| Fx::from_int(i * 4 - 32);
            list.push(
                id as u32,
                DrawItem3d::TileExtrusion {
                    spec: TileExtrusionSpec {
                        revision: u64::from(parts) * 2 + u64::from(mixed),
                        origin: WorldPos3::from_units(axis(id % 16), Fx::ZERO, axis(id / 16)),
                        cols: 4,
                        rows: 4,
                        cell_size: Fx::ONE,
                        step_height: Fx::ONE,
                        heights: vec![1; 16],
                        materials: (0..parts)
                            .map(|i| {
                                let mut m = Material3d::pbr(
                                    [Color::White, Color::Blue, Color::Red][i as usize % 3],
                                );
                                m.double_sided = mixed && i % 2 == 1;
                                m
                            })
                            .collect(),
                        cell_materials: (0..16).map(|i| i % parts).collect(),
                    },
                    cast_shadows: false,
                },
            );
        }
        list
    }

    pub fn run() {
        let mut cap = Capturer::new().unwrap();
        let overlay = DrawList::default();
        for (parts, mixed) in [(1, false), (16, false), (16, true)] {
            let list = tiles(parts, mixed);
            let mut times = Vec::new();
            let mut hash = 0;
            for i in 0..69 {
                take();
                let start = Instant::now();
                let image = cap.capture_3d(&list, &overlay, [720, 720]).unwrap();
                let elapsed = start.elapsed().as_secs_f64() * 1e6;
                if i == 0 {
                    hash = image
                        .pixels
                        .iter()
                        .fold(0u64, |a, &b| a.wrapping_mul(31).wrapping_add(b.into()));
                }
                black_box(image);
                if i >= 8 {
                    times.push(elapsed);
                }
            }
            times.sort_by(f64::total_cmp);
            let stats = cap.composer().d3().view_stats();
            assert_eq!(stats.draws, 256 * u32::from(parts));
            println!(
                "{parts},{mixed},{hash:x},{},{},{:.3},{:.3}",
                stats.draws, stats.triangles, times[30], times[57]
            );
        }
    }
}

fn main() {
    #[cfg(feature = "crowd-profile")]
    bench::run();
    #[cfg(not(feature = "crowd-profile"))]
    panic!("enable crowd-profile");
}

#[test]
#[cfg(feature = "crowd-profile")]
fn terrain_bindings_follow_chunk_and_culling_changes() {
    use render::{capture::Capturer, crowd_profile::take};
    let mut cap = Capturer::new().unwrap();
    for (parts, mixed, pipelines) in [(16, false, 1), (16, true, 4096), (1, false, 1)] {
        let list = bench::tiles(parts, mixed);
        take();
        cap.capture_3d(&list, &game::DrawList::default(), [256, 256])
            .unwrap();
        let counts = take();
        assert_eq!(counts.terrain_geometry, 256);
        assert_eq!(counts.terrain_pipelines, pipelines);
        assert_eq!(
            cap.composer().d3().view_stats().draws,
            256 * u32::from(parts)
        );
    }
}
