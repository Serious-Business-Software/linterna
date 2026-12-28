//! With more lights than fit, those that cannot be seen go first, wherever they are, and spot lights count like others.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Lighting3d, Material3d, Pose3d,
    Primitive3d, Projection3d, Sky3d, Tonemap3d,
};
use game::{Color, DrawList};
use render::capture::Capturer;
use render::d3::light_cells::{CellLight, MAX_LIGHTS, light_cells};
use render_core::frame3d::build_frame_3d;

fn cameras() -> [Projection3d; 2] {
    let far = Fx::from_int(50);
    [
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(50),
            near: Fx::ONE,
            far,
        },
        Projection3d::Orthographic {
            half_height: Fx::from_int(6),
            near: Fx::ONE,
            far,
        },
    ]
}

#[test]
fn lights_past_the_ends_of_the_view_give_way() {
    for projection in cameras() {
        let mut list = DrawList3d::new();
        let ahead = WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-1));
        list.set_camera(Camera3d::look_at(
            WorldPos3::ORIGIN,
            ahead,
            Vec3Fx::Y,
            projection,
        ));
        let f = build_frame_3d(&list, &list, 1.0, 1.6).unwrap();
        let at = |depth: f32| CellLight([[0.0, 0.0, -depth, 3.0], [1.0; 4], [0.0; 4], [0.0; 4]]);
        let left_out = |unseen: f32| {
            let mut lights = vec![at(unseen); 100];
            lights.extend(vec![at(20.0); MAX_LIGHTS]);
            light_cells(&f, &lights).left_out
        };
        for unseen in [60.0, 500.0, -10.0] {
            assert_eq!(left_out(unseen), 0, "{projection:?} at {unseen}");
        }
        // These reach into the view from just outside its ends.
        for seen in [52.0, -1.0] {
            assert_eq!(left_out(seen), 100, "{projection:?} at {seen}");
        }
    }
}

#[test]
fn a_spot_light_after_the_eighth_shines_by_itself() {
    let at = |x, y, z| WorldPos3::from_units(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z));
    let mut list = DrawList3d::new();
    let [_, projection] = cameras();
    list.set_camera(Camera3d::look_at(
        at(0, 0, 10),
        at(0, 0, 0),
        Vec3Fx::Y,
        projection,
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Black),
        ambient_intensity: Fx::ZERO,
        fog: None,
        tonemap: Tonemap3d::None,
    });
    list.push(
        1,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: at(0, 0, 0),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::new(Fx::from_int(30), Fx::from_int(30), Fx::ONE),
            shape: Primitive3d::Box,
            material: Material3d::pbr(Color::White),
            cast_shadows: false,
        },
    );
    // Eight that shine away from the wall, then one that shines on it.
    for i in 0..9 {
        let forward = if i == 8 { -1 } else { 1 };
        list.push(
            2,
            DrawItem3d::Light {
                kind: Light3dKind::Spot {
                    pos: at(3, 0, 4),
                    direction: Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(forward)),
                    range: Fx::from_int(8),
                    inner_cone: Angle::from_degrees(15),
                    outer_cone: Angle::from_degrees(20),
                },
                color: Color::White,
                intensity: Fx::from_int(20),
                shadows: false,
            },
        );
    }
    let mut cap = Capturer::new().unwrap();
    let mut spot = |list: &DrawList3d| {
        let img = cap
            .capture_3d(list, &DrawList::default(), [120, 120])
            .unwrap();
        [img.pixel(90, 60)[1], img.pixel(30, 60)[1]]
    };
    assert_eq!(spot(&list), [0, 0]);
    list.set_lighting(Lighting3d::LIGHTS_ONLY);
    let [lit, beside] = spot(&list);
    assert!(lit > 100, "{lit}");
    assert_eq!(beside, 0);
}
