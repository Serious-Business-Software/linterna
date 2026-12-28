//! Every point and spot light of a scene is read as shaders need it.

use fixed::{Angle, Fx, Vec3Fx, WorldPos3};
use game::d3::{Camera3d, DrawItem3d, DrawList3d, Light3dKind, Projection3d};
use game::{Color, Rgba};
use render::d3::light_cells::cell_lights;
use render_core::frame3d::build_frames_3d;

fn light(kind: Light3dKind) -> DrawItem3d {
    DrawItem3d::Light {
        kind,
        color: Color::Rgba(Rgba::new(255, 0, 255, 255)),
        intensity: Fx::from_int(3),
        shadows: false,
    }
}

#[test]
fn no_light_is_dropped_and_places_are_from_the_camera() {
    let mut list = DrawList3d::new();
    list.set_camera(Camera3d::look_at(
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(10)),
        WorldPos3::ORIGIN,
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(50),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(100),
        },
    ));
    list.push(
        1,
        light(Light3dKind::Directional {
            direction: -Vec3Fx::Y,
        }),
    );
    for x in 0..19 {
        let pos = WorldPos3::from_units(Fx::from_int(x), Fx::ZERO, Fx::ZERO);
        let range = Fx::from_int(4);
        list.push(2, light(Light3dKind::Point { pos, range }));
    }
    list.push(
        3,
        light(Light3dKind::Spot {
            pos: WorldPos3::ORIGIN,
            direction: Vec3Fx::new(Fx::ZERO, Fx::from_int(-5), Fx::ZERO),
            range: Fx::from_int(7),
            inner_cone: Angle::from_degrees(0),
            outer_cone: Angle::from_degrees(60),
        }),
    );
    let frames = build_frames_3d(&list, &list, 1.0, [64, 64]);
    let lights = cell_lights(&list, &frames[0]);
    assert_eq!(lights.len(), 20);
    assert_eq!(lights[18].0[0], [18.0, 0.0, -10.0, 4.0]);
    assert_eq!(lights[18].0[1], [1.0, 0.0, 1.0, 3.0]);
    assert_eq!(lights[18].0[3][1], 0.0, "a point light is no spot");
    let [place, _, way, cone] = lights[19].0;
    assert_eq!(place, [0.0, 0.0, -10.0, 7.0]);
    assert_eq!(way, [0.0, -1.0, 0.0, 1.0]);
    assert!((cone[0] - 0.5).abs() < 1e-3 && cone[1] == 1.0, "{cone:?}");
}
