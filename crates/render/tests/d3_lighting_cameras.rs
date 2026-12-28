//! With light between surfaces on, each camera of a split screen draws what it would draw alone, whatever the sizes.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Lighting3d, Material3d, Pose3d,
    Primitive3d, Projection3d,
};
use game::render::Viewport;
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::readback::RgbaImage;

fn at(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10))
}

fn camera(i: usize, [x, y, w, h]: [i32; 4]) -> Camera3d {
    let eye = [
        at(20, 40, 70),
        at(-70, 30, 10),
        at(5, 90, 20),
        at(40, 20, -60),
    ][i];
    let projection = match i {
        2 => Projection3d::Orthographic {
            half_height: Fx::from_int(4),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(50),
        },
        _ => Projection3d::Perspective {
            fov_y: Angle::from_degrees(50),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(50),
        },
    };
    let part = |v| Fx::ratio(v, 8);
    Camera3d {
        viewport: Viewport {
            x: part(x),
            y: part(y),
            w: part(w),
            h: part(h),
        },
        ..Camera3d::look_at(eye, WorldPos3::ORIGIN, Vec3Fx::Y, projection)
    }
}

/// Coloured boxes on a white floor, with a sun and twenty lamps.
fn scene(cameras: &[(usize, [i32; 4])], lighting: Option<Lighting3d>) -> DrawList3d {
    let mut list = DrawList3d::new();
    for (n, &(i, part)) in cameras.iter().enumerate() {
        match n {
            0 => list.set_camera(camera(i, part)),
            _ => list.add_camera(camera(i, part)),
        }
    }
    list.set_environment(Environment3d {
        ambient_intensity: Fx::ratio(1, 2),
        ..Environment3d::default()
    });
    let mut block = |pos, [w, h, d]: [i32; 3], color| {
        list.push(
            1,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos,
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::new(Fx::ratio(w, 10), Fx::ratio(h, 10), Fx::ratio(d, 10)),
                shape: Primitive3d::Box,
                material: Material3d::pbr(color),
                cast_shadows: false,
            },
        );
    };
    block(at(0, -5, 0), [90, 10, 90], Color::White);
    block(at(-10, 8, -5), [15, 16, 10], Color::Red);
    block(at(12, 5, 4), [10, 10, 20], Color::Green);
    let sun = Light3dKind::Directional {
        direction: Vec3Fx::new(Fx::ratio(-3, 10), Fx::from_int(-1), Fx::ratio(-5, 10)),
    };
    let lamp = |i: i32| Light3dKind::Point {
        pos: at(i % 5 * 18 - 36, 6, i / 5 * 22 - 33),
        range: Fx::from_int(2),
    };
    for (i, kind) in std::iter::once(sun).chain((0..20).map(lamp)).enumerate() {
        list.push(
            2,
            DrawItem3d::Light {
                kind,
                color: Color::Rgba(Rgba::new(
                    255,
                    90 + (i * 8) as u8,
                    255 - (i * 12) as u8,
                    255,
                )),
                intensity: Fx::ONE,
                shadows: false,
            },
        );
    }
    if let Some(lighting) = lighting {
        list.set_lighting(lighting);
    }
    list
}

fn draw(cap: &mut Capturer, list: &DrawList3d, size: [u32; 2]) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), size).unwrap()
}

/// How much the pixels of a camera's part differ from that camera's own picture, at most, leaving out `but`.
fn worst(whole: &RgbaImage, alone: &RgbaImage, [x, y]: [u32; 2], but: Option<[u32; 4]>) -> u8 {
    let mut most = 0;
    for py in 0..alone.height {
        for px in 0..alone.width {
            let (sx, sy) = (x + px, y + py);
            let covered = |[a, b, w, h]: [u32; 4]| sx >= a && sx < a + w && sy >= b && sy < b + h;
            if but.is_some_and(covered) {
                continue;
            }
            let (a, b) = (whole.pixel(sx, sy), alone.pixel(px, py));
            most = (0..4).map(|c| a[c].abs_diff(b[c])).fold(most, u8::max);
        }
    }
    most
}

/// Draws the cameras together, then each alone in a picture of its own size.
fn each_as_alone(cap: &mut Capturer, cameras: &[(usize, [i32; 4])], size: [u32; 2]) {
    let on = Some(Lighting3d::default());
    let whole = draw(cap, &scene(cameras, on), size);
    let rect = |[x, y, w, h]: [i32; 4]| {
        [
            x as u32 * size[0] / 8,
            y as u32 * size[1] / 8,
            w as u32 * size[0] / 8,
            h as u32 * size[1] / 8,
        ]
    };
    for (n, &(i, part)) in cameras.iter().enumerate() {
        let [x, y, w, h] = rect(part);
        let alone = draw(cap, &scene(&[(i, [0, 0, 8, 8])], on), [w, h]);
        // A later camera may lie on top of this one, and edges are smoothed one pixel past it, as they are without the
        // light.
        let over = cameras.get(n + 1).map(|c| rect(c.1));
        let over =
            over.map(|[x, y, w, h]| [x.saturating_sub(1), y.saturating_sub(1), w + 2, h + 2]);
        let over = over.filter(|_| cameras.len() == 2);
        let most = worst(&whole, &alone, [x, y], over);
        assert!(most <= 2, "camera {n} of {}: {most}", cameras.len());
        let off = draw(cap, &scene(&[(i, [0, 0, 8, 8])], None), [w, h]);
        assert!(
            worst(&alone, &off, [0, 0], None) > 8,
            "camera {i} takes no light"
        );
    }
}

#[test]
fn two_three_and_four_cameras_of_different_sizes_draw_as_if_alone() {
    let mut cap = Capturer::new().unwrap();
    let size = [320, 240];
    each_as_alone(&mut cap, &[(0, [0, 0, 5, 8]), (1, [5, 0, 3, 8])], size);
    let three = [(0, [0, 0, 8, 4]), (1, [0, 4, 3, 4]), (2, [3, 4, 5, 4])];
    each_as_alone(&mut cap, &three, size);
    let four = [
        (0, [0, 0, 4, 4]),
        (1, [4, 0, 4, 4]),
        (2, [0, 4, 6, 4]),
        (3, [6, 4, 2, 4]),
    ];
    each_as_alone(&mut cap, &four, size);
}

#[test]
fn a_small_picture_inside_a_large_one_draws_as_if_alone() {
    let mut cap = Capturer::new().unwrap();
    let cameras = [(0, [0, 0, 8, 8]), (3, [5, 1, 2, 2])];
    each_as_alone(&mut cap, &cameras, [320, 240]);
}

#[test]
fn a_new_size_or_number_of_cameras_leaves_nothing_behind() {
    let on = Some(Lighting3d::default());
    let one = scene(&[(0, [0, 0, 8, 8])], on);
    let two = scene(&[(1, [0, 0, 4, 8]), (2, [4, 0, 4, 8])], on);
    let mut cap = Capturer::new().unwrap();
    for (list, size) in [
        (&one, [320, 240]),
        (&two, [320, 240]),
        (&one, [97, 201]),
        (&two, [641, 33]),
        (&one, [320, 240]),
        (&two, [97, 201]),
    ] {
        let fresh = draw(&mut Capturer::new().unwrap(), list, size);
        assert_eq!(draw(&mut cap, list, size).pixels, fresh.pixels, "{size:?}");
    }
}
