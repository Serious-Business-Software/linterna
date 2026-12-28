//! What no camera sees is left out, and that changes no byte of a picture.

mod support {
    pub mod cameras;
    pub mod every_kind;
}

use fixed::{Fx, QuatFx, Vec3Fx};
use game::d3::{
    AlphaMode3d, Camera3d, DrawItem3d, DrawList3d, Lighting3d, Material3d, Pose3d, Primitive3d,
};
use game::render::Viewport;
use game::{Color, Rgba};
use render::capture::Capturer;
use render::gpu::Gpu;
use support::cameras::{at, both, camera, cameras, narrow};
use support::every_kind::{KINDS, Things};

fn same_from_everywhere(cap: &mut Capturer) {
    let things = Things::new();
    let (mut fewer, all) = (0, cameras());
    for (i, &camera) in all.iter().enumerate() {
        for lighting in [None, Some(Lighting3d::default())] {
            let mut list = things.scene(None, lighting);
            list.set_camera(camera);
            let [(skipped, less), (whole, more)] = both(cap, &list);
            assert!(skipped == whole, "camera {i}, {lighting:?}");
            assert_eq!(more.hidden, 0);
            assert_eq!(less.parts, more.parts);
            assert!(less.draws <= more.draws && less.triangles <= more.triangles);
            fewer += usize::from(less.draws < more.draws);
        }
    }
    assert!(fewer > all.len(), "only {fewer} pictures had less to draw");
}

#[test]
fn the_picture_is_the_same_from_everywhere() {
    same_from_everywhere(&mut Capturer::new().unwrap());
}

/// Skipped where there is no OpenGL ES 3.0.
#[test]
fn the_picture_is_the_same_with_opengl_es() {
    match Gpu::new_gles() {
        Ok(gpu) => same_from_everywhere(&mut Capturer::with_gpu(gpu)),
        Err(e) => eprintln!("the_picture_is_the_same_with_opengl_es: skipped: {e:#}"),
    }
}

/// Each kind alone, far beside the view, is not drawn.
#[test]
fn every_kind_out_of_view_is_left_out() {
    let mut cap = Capturer::new().unwrap();
    let things = Things::new();
    // Skinned models are looked at in a step of their own, splats in their own way, and lines are one draw.
    for (i, name) in KINDS
        .iter()
        .enumerate()
        .filter(|(i, _)| ![6, 13, 14, 15].contains(i))
    {
        let mut list = DrawList3d::new();
        things.push(&mut list, i);
        list.set_camera(camera([0, 0, 120], [0, 0, 0], narrow(50)));
        let [(_, near), _] = both(&mut cap, &list);
        assert!(near.draws > 0 && near.hidden == 0, "{name}: {near:?}");
        list.set_camera(camera([0, 0, 120], [900, 0, 0], narrow(50)));
        let [(_, away), (_, whole)] = both(&mut cap, &list);
        assert_eq!((away.draws, away.triangles), (0, 0), "{name}");
        assert_eq!(away.hidden, away.parts, "{name}");
        assert_eq!(whole.draws, near.draws, "{name}");
    }
}

#[test]
fn each_camera_leaves_out_its_own() {
    let mut cap = Capturer::new().unwrap();
    let things = Things::new();
    let part = |[x, y, w, h]: [i32; 4], c: Camera3d| Camera3d {
        viewport: Viewport {
            x: Fx::ratio(x, 8),
            y: Fx::ratio(y, 8),
            w: Fx::ratio(w, 8),
            h: Fx::ratio(h, 8),
        },
        ..c
    };
    let all = cameras();
    // A split screen, and a small picture inside a large one.
    for places in [[[0, 0, 4, 8], [4, 0, 4, 8]], [[0, 0, 8, 8], [5, 5, 2, 2]]] {
        for pair in all.chunks_exact(2) {
            let mut list = things.scene(None, None);
            list.set_camera(part(places[0], pair[0]));
            list.add_camera(part(places[1], pair[1]));
            let [(skipped, less), (whole, more)] = both(&mut cap, &list);
            assert!(skipped == whole, "{places:?}, {pair:?}");
            assert!(less.hidden > 0 && less.draws < more.draws);
        }
    }
}

/// A slab high above the camera still darkens the floor in view. The floor casts too, so that the shadow map reaches it.
#[test]
fn what_is_out_of_view_still_casts_its_shadow() {
    let mut cap = Capturer::new().unwrap();
    let picture = |cap: &mut Capturer, alpha_mode, casts: bool| {
        let mut list = DrawList3d::new();
        list.set_camera(camera([0, 20, 40], [0, 0, 0], narrow(40)));
        let slab = |pos, size: [i32; 3], alpha_mode, cast_shadows| DrawItem3d::Primitive {
            pose: Pose3d {
                pos,
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::new(
                Fx::ratio(size[0], 10),
                Fx::ratio(size[1], 10),
                Fx::ratio(size[2], 10),
            ),
            shape: Primitive3d::Box,
            material: Material3d {
                alpha_mode,
                ..Material3d::pbr(Color::Rgba(Rgba::new(200, 200, 200, 255)))
            },
            cast_shadows,
        };
        list.push(
            1,
            slab(at(0, -2, 0), [90, 2, 90], AlphaMode3d::Opaque, true),
        );
        list.push(2, slab(at(0, 90, 0), [20, 2, 20], alpha_mode, casts));
        list.push(
            3,
            DrawItem3d::Light {
                kind: game::d3::Light3dKind::Directional {
                    direction: Vec3Fx::new(Fx::ZERO, Fx::from_int(-1), Fx::ZERO),
                },
                color: Color::White,
                intensity: Fx::ONE,
                shadows: true,
            },
        );
        both(cap, &list)
    };
    for alpha_mode in [AlphaMode3d::Opaque, AlphaMode3d::Blend] {
        let [(skipped, less), (whole, _)] = picture(&mut cap, alpha_mode, true);
        assert!(skipped == whole, "{alpha_mode:?}");
        assert_eq!((less.hidden, less.shadow_draws), (1, 2), "{alpha_mode:?}");
        let [(light, _), _] = picture(&mut cap, alpha_mode, false);
        assert!(light != skipped, "{alpha_mode:?}: no shadow is in view");
    }
}
