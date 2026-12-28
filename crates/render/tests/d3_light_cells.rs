//! The light lists of a view's cells never leave out a light that reaches a point, for either kind of camera.

use fixed::{Angle, Fx, Rng, Vec3Fx, WorldPos3};
use game::d3::{Camera3d, DrawList3d, Projection3d};
use render::d3::light_cells::{CELLS, CellLight, FIRST_CELL, LightCells, MAX_LIGHTS, light_cells};
use render_core::frame3d::{Frame3d, build_frame_3d};

fn frame(projection: Projection3d) -> Frame3d {
    let eye = WorldPos3::from_units(Fx::from_int(3), Fx::from_int(2), Fx::from_int(-1));
    let target = WorldPos3::from_units(Fx::from_int(9), Fx::ZERO, Fx::from_int(-20));
    let mut list = DrawList3d::new();
    list.set_camera(Camera3d::look_at(eye, target, Vec3Fx::Y, projection));
    build_frame_3d(&list, &list, 1.0, 1.6).unwrap()
}

fn cameras() -> [Frame3d; 2] {
    let (near, far) = (Fx::ratio(1, 10), Fx::from_int(200));
    let fov_y = Angle::from_degrees(60);
    let half_height = Fx::from_int(12);
    [
        frame(Projection3d::Perspective { fov_y, near, far }),
        frame(Projection3d::Orthographic {
            half_height,
            near: Fx::from_int(-50),
            far,
        }),
    ]
}

/// A number from `-size` to `size`.
fn spread(rng: &mut Rng, size: f32) -> f32 {
    (rng.next_u32() as f32 / u32::MAX as f32 * 2.0 - 1.0) * size
}

fn point(rng: &mut Rng, size: f32) -> [f32; 3] {
    [0; 3].map(|_| spread(rng, size))
}

fn light(pos: [f32; 3], range: f32) -> CellLight {
    CellLight([
        [pos[0], pos[1], pos[2], range],
        [1.0; 4],
        [0.0; 4],
        [0.0; 4],
    ])
}

/// Which lights the lists give a point, found the way the shader does it, with the shader's 32-bit numbers.
fn listed(cells: &LightCells, f: &Frame3d, p: [f32; 3]) -> u128 {
    let [first, scale, _, perspective] = cells.texels[0].map(f32::from_bits);
    let depth = -(0..3).map(|k| f.camera_rot[2][k] * p[k]).sum::<f32>();
    if perspective > 0.5 && depth <= 0.0 {
        return u128::MAX;
    }
    let m = &f.camera_view_proj;
    let clip = |r: usize| m[0][r] * p[0] + m[1][r] * p[1] + m[2][r] * p[2] + m[3][r];
    let across = |r: usize, n: usize| {
        let at = (clip(r) / clip(3) * 0.5 + 0.5) * n as f32;
        (at.floor().max(0.0) as usize).min(n - 1)
    };
    let along = if perspective > 0.5 {
        depth.log2()
    } else {
        depth
    };
    let slice = (((along - first) * scale).floor().max(0.0) as usize).min(CELLS[2] - 1);
    let cell = across(0, CELLS[0]) + CELLS[0] * (across(1, CELLS[1]) + CELLS[1] * slice);
    let bits = cells.texels[FIRST_CELL + cell];
    (0..4).fold(0, |all, k| all | u128::from(bits[k]) << (32 * k))
}

#[test]
fn no_point_misses_a_light_that_reaches_it() {
    let mut rng = Rng::new(7);
    for f in cameras() {
        for size in [4.0, 30.0, 3000.0] {
            let lights: Vec<CellLight> = (0..MAX_LIGHTS)
                .map(|i| light(point(&mut rng, size), size * 0.02 * (1 + i % 30) as f32))
                .collect();
            let cells = light_cells(&f, &lights);
            assert_eq!(cells.left_out, 0);
            let (mut reached, mut given) = (0u32, 0u32);
            for i in 0..20_000 {
                // Half of the points lie at the very edge of a light, where a list is most likely to be wrong.
                let p = if i % 2 == 0 {
                    point(&mut rng, size)
                } else {
                    let [x, y, z, r] = lights[i % MAX_LIGHTS].0[0];
                    let d = point(&mut rng, 1.0);
                    let l = d[0].hypot(d[1]).hypot(d[2]).max(1e-3) / (r * 0.9999);
                    [x + d[0] / l, y + d[1] / l, z + d[2] / l]
                };
                let got = listed(&cells, &f, p);
                for (k, one) in lights.iter().enumerate() {
                    let [x, y, z, r] = one.0[0];
                    let far = (p[0] - x).hypot(p[1] - y).hypot(p[2] - z);
                    if far < r {
                        reached += 1;
                        assert!(got >> k & 1 == 1, "light {k} at {p:?}, {far} of {r}");
                    }
                }
                given += got.count_ones();
            }
            assert!(reached > 10_000, "{reached}");
            assert!(given < 20_000 * 100, "the lists are short: {given}");
        }
    }
}

#[test]
fn a_small_light_is_in_few_cells() {
    for f in cameras() {
        let ahead = [2, 1, 0].map(|k| -f.camera_rot[2][2 - k] * 20.0);
        let lights = [light(ahead, 1.0), light(ahead.map(|v| v * 4.0), 1.0)];
        let cells = light_cells(&f, &lights);
        let with = |k: u32| {
            let all = cells.texels[FIRST_CELL..].iter();
            all.filter(|c| c[0] >> k & 1 == 1).count()
        };
        for k in 0..2 {
            assert!((1..=60).contains(&with(k)), "{}", with(k));
        }
    }
}

#[test]
fn past_the_limit_the_lights_in_view_come_first() {
    let [f, _] = cameras();
    let ahead = |by: f32| [0, 1, 2].map(|k| -f.camera_rot[2][k] * by);
    let mut lights = vec![light(ahead(-50.0), 2.0); 100];
    lights.extend(vec![light(ahead(20.0), 2.0); MAX_LIGHTS]);
    let cells = light_cells(&f, &lights);
    assert_eq!(cells.left_out, 0);
    assert_eq!(listed(&cells, &f, ahead(20.0)), u128::MAX);
    lights.extend(vec![light(ahead(20.0), 2.0); 3]);
    assert_eq!(light_cells(&f, &lights).left_out, 3);
}
