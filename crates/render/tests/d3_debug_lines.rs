//! Debug lines in the 3D picture: hidden by walls or seen through them, for every camera and level of detail, and never
//! in the passes that measure a scene.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DebugLine3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Material3d, Pose3d,
    Primitive3d, Projection3d, Shading3d, Sky3d, Tonemap3d,
};
use game::render::{Detail, Viewport};
use game::{Color, DrawList, Rgba};
use render::capture::{CapturePass3d, Capturer};
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [160, 160];
const CYAN: Rgba = Rgba::new(0, 255, 255, 255);
const WALL: Rgba = Rgba::new(60, 40, 40, 255);

/// A place in hundredths of a unit.
fn at(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::ratio(x, 100), Fx::ratio(y, 100), Fx::ratio(z, 100))
}

fn perspective() -> Projection3d {
    Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    }
}

/// A black picture from `eye` towards `target`.
fn view(eye: WorldPos3, target: WorldPos3, projection: Projection3d) -> DrawList3d {
    let mut list = DrawList3d::new();
    list.set_camera(Camera3d::look_at(eye, target, Vec3Fx::Y, projection));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Black),
        ambient_intensity: Fx::ZERO,
        fog: None,
        tonemap: Tonemap3d::None,
    });
    list
}

fn ahead() -> DrawList3d {
    view(WorldPos3::ORIGIN, at(0, 0, -1000), perspective())
}

/// A box whose sides are `scale` long.
fn block(pos: WorldPos3, scale: [i32; 3]) -> DrawItem3d {
    let [x, y, z] = scale.map(Fx::from_int);
    DrawItem3d::Primitive {
        pose: Pose3d {
            pos,
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::new(x, y, z),
        shape: Primitive3d::Box,
        material: Material3d {
            shading: Shading3d::Unlit,
            ..Material3d::pbr(Color::Rgba(WALL))
        },
        cast_shadows: false,
    }
}

fn line(from: WorldPos3, to: WorldPos3, xray: bool) -> DebugLine3d {
    DebugLine3d {
        from,
        to,
        color: Color::Rgba(CYAN),
        xray,
    }
}

/// A level line across the middle of the picture, `z` hundredths away along the z axis.
fn across(z: i32, xray: bool) -> DebugLine3d {
    line(at(-200, 1, z), at(200, 1, z), xray)
}

fn picture(cap: &mut Capturer, list: &DrawList3d) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), SIZE).unwrap()
}

/// The cyan pixels with `x` in a range.
fn cyan_in(image: &RgbaImage, columns: std::ops::Range<u32>) -> usize {
    let cyan = |x, y| {
        let [r, g, b, _] = image.pixel(x, y);
        g > 100 && b > 100 && r < 90
    };
    let rows = |x| (0..SIZE[1]).filter(|&y| cyan(x, y)).count();
    columns.map(rows).sum()
}

fn cyan(image: &RgbaImage) -> usize {
    cyan_in(image, 0..SIZE[0])
}

#[test]
fn the_shader_is_portable() {
    let shader = render::d3::lines::LINES_3D_WGSL;
    assert_eq!(
        render::shader::portable_violations(shader),
        Vec::<String>::new()
    );
}

#[test]
fn a_wall_hides_a_line_behind_it_unless_the_line_is_an_xray() {
    let mut cap = Capturer::new().unwrap();
    let mut hits = |z, xray| {
        let mut list = ahead();
        list.push(1, block(at(0, 0, -500), [8, 8, 1]));
        list.push_debug_line(1, across(z, xray));
        cyan(&picture(&mut cap, &list))
    };
    let (before, behind, through) = (hits(-300, false), hits(-700, false), hits(-700, true));
    assert!(before >= 100, "in front: {before}");
    assert_eq!(behind, 0, "behind");
    assert!(through >= 50, "through: {through}");
}

#[test]
fn a_line_on_a_surface_shows_whole_and_one_just_behind_it_does_not() {
    let mut cap = Capturer::new().unwrap();
    let flat = Projection3d::Orthographic {
        half_height: Fx::from_int(4),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    for projection in [perspective(), flat] {
        // The wall's face is 10 units away.
        let mut hits = |z, wall: bool| {
            let mut list = view(WorldPos3::ORIGIN, at(0, 0, -1000), projection);
            if wall {
                list.push(1, block(at(0, 0, -1050), [9, 9, 1]));
            }
            list.push_debug_line(1, across(z, false));
            cyan(&picture(&mut cap, &list))
        };
        let (free, on) = (hits(-1000, false), hits(-1000, true));
        assert!(free >= 40, "{projection:?} {free}");
        assert_eq!(on, free, "{projection:?} on the face");
        assert_eq!(hits(-1015, true), 0, "{projection:?} just behind");
    }
    // A floor seen from above at an angle, with a line along it and one across it.
    let mut hits = |floor: bool| {
        let mut list = view(at(0, 500, 500), WorldPos3::ORIGIN, perspective());
        if floor {
            list.push(1, block(at(0, -50, 0), [20, 1, 20]));
        }
        list.push_debug_line(1, line(at(-200, 0, 13), at(200, 0, 13), false));
        list.push_debug_line(1, line(at(33, 0, -200), at(33, 0, 200), false));
        cyan(&picture(&mut cap, &list))
    };
    let free = hits(false);
    assert!(free >= 80, "{free}");
    assert_eq!(hits(true), free);
}

#[test]
fn a_line_has_the_colour_and_strength_it_was_given() {
    let mut cap = Capturer::new().unwrap();
    let mut drawn = |color| {
        let mut list = ahead();
        let across = across(-300, false);
        list.push_debug_line(
            1,
            DebugLine3d {
                color: Color::Rgba(color),
                ..across
            },
        );
        let image = picture(&mut cap, &list);
        let column = (70..90).map(|y| image.pixel(80, y));
        column.max_by_key(|p| p[1]).unwrap()
    };
    let whole = drawn(Rgba::new(30, 200, 90, 255));
    for (got, wanted) in whole.into_iter().zip([30, 200, 90]) {
        assert!(got.abs_diff(wanted) <= 2, "{whole:?}");
    }
    let half = drawn(Rgba::new(30, 200, 90, 128));
    assert!((130..160).contains(&half[1]), "{half:?}");
}

#[test]
fn a_game_without_lines_makes_no_pipeline_and_draws_as_before() {
    let mut cap = Capturer::new().unwrap();
    let mut scene = ahead();
    scene.push(1, block(at(0, 0, -500), [2, 2, 1]));
    let before = picture(&mut cap, &scene);
    assert!(!cap.composer().d3().has_line_pipelines());
    let mut lined = scene.clone();
    lined.push_debug_line(1, across(-300, false));
    let with_line = picture(&mut cap, &lined);
    assert!(cap.composer().d3().has_line_pipelines());
    assert_ne!(with_line.pixels, before.pixels);
    assert_eq!(picture(&mut cap, &scene).pixels, before.pixels);
}

#[test]
fn every_camera_draws_the_lines_in_its_own_part() {
    let mut cap = Capturer::new().unwrap();
    let mut list = ahead();
    let mut left = list.cameras()[0];
    left.viewport = Viewport::LEFT_HALF;
    list.set_camera(left);
    // The right half looks the other way.
    let mut right = Camera3d::look_at(WorldPos3::ORIGIN, at(0, 0, 1000), Vec3Fx::Y, perspective());
    right.viewport = Viewport::RIGHT_HALF;
    list.add_camera(right);
    let mut one = list.clone();
    one.push_debug_line(1, across(-300, false));
    let image = picture(&mut cap, &one);
    assert!(cyan_in(&image, 0..80) >= 70);
    assert_eq!(cyan_in(&image, 80..160), 0, "behind the right camera");
    let mut both = one;
    both.push_debug_line(1, across(300, false));
    let image = picture(&mut cap, &both);
    assert!(cyan_in(&image, 0..80) >= 70 && cyan_in(&image, 80..160) >= 70);
}

#[test]
fn lines_show_at_every_level_of_detail_with_a_sun_or_without() {
    let mut cap = Capturer::new().unwrap();
    // Nothing but a camera and a line, then a lit scene that casts a shadow.
    let mut alone = ahead();
    alone.push_debug_line(1, across(-300, false));
    let mut sunny = alone.clone();
    let mut wall = block(at(0, 0, -500), [8, 8, 1]);
    if let DrawItem3d::Primitive { cast_shadows, .. } = &mut wall {
        *cast_shadows = true;
    }
    sunny.push(1, wall);
    sunny.push(
        2,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::ZERO, -Fx::ONE, -Fx::ONE),
            },
            color: Color::White,
            intensity: Fx::ONE,
            shadows: true,
        },
    );
    for detail in Detail::ALL {
        cap.composer().set_detail(detail);
        for (name, list) in [("alone", &alone), ("sunny", &sunny)] {
            let hits = cyan(&picture(&mut cap, list));
            assert!(hits >= 100, "{detail:?} {name}: {hits}");
        }
    }
}

#[test]
fn many_lines_and_the_farthest_places_are_drawn_safely() {
    let mut cap = Capturer::new().unwrap();
    let mut list = ahead();
    list.push_debug_line(1, across(-300, false));
    let few = cyan(&picture(&mut cap, &list));
    // Lines out of sight, then one in sight at the very end of the buffer.
    let mut many = ahead();
    for _ in 0..40_000 {
        many.push_debug_line(1, line(at(0, 0, 300), at(0, 100, 300), false));
    }
    many.push_debug_line(1, across(-300, true));
    assert_eq!(cyan(&picture(&mut cap, &many)), few);
    let far = |chunk| WorldPos3 {
        chunk: [chunk; 3],
        local: [Fx(i32::MAX); 3],
    };
    let mut wild = list.clone();
    wild.push_debug_line(2, line(far(i32::MIN), far(i32::MAX), false));
    wild.push_debug_line(2, line(WorldPos3::ORIGIN, far(i32::MAX), true));
    wild.push_debug_line(2, line(WorldPos3::ORIGIN, WorldPos3::ORIGIN, true));
    picture(&mut cap, &wild);
    assert_eq!(
        cyan(&picture(&mut cap, &list)),
        few,
        "and all is well after"
    );
}

#[test]
fn the_passes_that_measure_a_scene_leave_lines_out() {
    let mut cap = Capturer::new().unwrap();
    let mut scene = ahead();
    scene.push(4, block(at(0, 0, -500), [2, 2, 1]));
    let mut lined = scene.clone();
    lined.push_debug_line(4, across(-300, false));
    lined.push_debug_line(9, across(-700, true));
    assert_ne!(
        picture(&mut cap, &scene).pixels,
        picture(&mut cap, &lined).pixels
    );
    for pass in [
        CapturePass3d::Depth,
        CapturePass3d::WorldNormal,
        CapturePass3d::ObjectId,
        CapturePass3d::Wireframe,
    ] {
        let mut shot = |list| {
            cap.capture_pass_3d(list, &DrawList::default(), SIZE, pass)
                .unwrap()
                .pixels
        };
        assert!(shot(&scene) == shot(&lined), "{pass:?}");
    }
    let ids = |list, cap: &mut Capturer| cap.capture_ids_3d(list, SIZE).unwrap().ids;
    assert_eq!(ids(&scene, &mut cap), ids(&lined, &mut cap));
}

/// OpenGL ES 3.0 is the nearest thing to WebGL2 outside a browser. Skipped where there is none.
#[test]
fn lines_draw_with_opengl_es() {
    let gpu = match render::gpu::Gpu::new_gles() {
        Ok(gpu) => gpu,
        Err(e) => {
            eprintln!("lines_draw_with_opengl_es: skipped: {e:#}");
            return;
        }
    };
    let mut cap = Capturer::with_gpu(gpu);
    let mut list = ahead();
    list.push(1, block(at(0, 0, -500), [8, 8, 1]));
    list.push_debug_line(1, across(-700, false));
    assert_eq!(cyan(&picture(&mut cap, &list)), 0, "behind the wall");
    list.push_debug_line(1, across(-300, false));
    list.push_debug_line(1, across(-700, true));
    assert!(cyan(&picture(&mut cap, &list)) >= 100);
}
