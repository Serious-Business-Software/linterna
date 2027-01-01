//! Where one thing is from another: the same numbers in every frame while both keep still, whatever the camera does.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::Color;
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, HeightFieldSpec, LampShadows3d, Light3dKind, Material3d,
    Pose3d, Primitive3d, Projection3d,
};
use render_core::frame3d::build_frame_3d;

/// Places in raw units, of which one unit has 65,536.
fn raw(place: [i32; 3]) -> WorldPos3 {
    WorldPos3::ORIGIN.offset(Vec3Fx::new(Fx(place[0]), Fx(place[1]), Fx(place[2])))
}

fn thing(place: [i32; 3]) -> DrawItem3d {
    DrawItem3d::Primitive {
        pose: Pose3d {
            pos: raw(place),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        shape: Primitive3d::Box,
        material: Material3d::pbr(Color::White),
        cast_shadows: true,
    }
}

fn lamp(place: [i32; 3]) -> DrawItem3d {
    DrawItem3d::Light {
        kind: Light3dKind::Point {
            pos: raw(place),
            range: Fx::from_int(10),
        },
        color: Color::White,
        intensity: Fx::ONE,
        shadows: true,
    }
}

fn ground(place: [i32; 3]) -> DrawItem3d {
    DrawItem3d::HeightField {
        spec: HeightFieldSpec {
            revision: 1,
            origin: raw(place),
            cols: 2,
            rows: 2,
            cell_size: Fx::ONE,
            heights: vec![Fx::ZERO; 4],
            material: Material3d::pbr(Color::White),
        },
        cast_shadows: true,
    }
}

fn list(eye: [i32; 3], items: &[DrawItem3d], shadows: bool) -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let to = raw([0, 0, 0]);
    list.set_camera(Camera3d::look_at(raw(eye), to, Vec3Fx::Y, projection));
    for (id, item) in (1..).zip(items) {
        list.push(id, item.clone());
    }
    if shadows {
        list.set_lamp_shadows(LampShadows3d::default());
    }
    list
}

const LAMP: [i32; 3] = [123_457, 234_567, -345_679];
const THING: [i32; 3] = [-7_654_321, 76_543, 1_234_567];

#[test]
fn what_keeps_still_has_the_same_place_in_every_frame() {
    let items = [lamp(LAMP), thing(THING), ground(THING)];
    let wanted = [0, 1, 2].map(|k| (THING[k] - LAMP[k]) as f32 / 65536.0);
    let eyes = [[0, 90_001, 400_003], [70_007, 80_003, 300_017]];
    let [before, now] = eyes.map(|eye| list(eye, &items, true));
    for alpha in [0.0, 0.1, 0.333_333, 0.5, 0.7, 0.999, 1.0] {
        let frame = build_frame_3d(&before, &now, alpha, 1.0).unwrap();
        for item in [1, 2] {
            let found = frame.place_from(0, item).unwrap();
            let bits = [found, wanted].map(|v| v.map(f32::to_bits));
            assert_eq!(bits[0], bits[1], "item {item} at {alpha}: {found:?}");
        }
    }
}

#[test]
fn what_moves_is_between_its_places() {
    let eye = [0, 0, 400_000];
    let before = list(eye, &[lamp([0, 0, 0]), thing([65_536, 0, 0])], true);
    let now = list(
        eye,
        &[lamp([0, 65_536, 0]), thing([3 * 65_536, 0, 0])],
        true,
    );
    let frame = build_frame_3d(&before, &now, 0.25, 1.0).unwrap();
    assert_eq!(frame.place_from(0, 1), Some([1.5, -0.25, 0.0]));
    assert_eq!(frame.place_from(1, 0), Some([-1.5, 0.25, 0.0]));
}

#[test]
fn only_scenes_with_shadows_of_lamps_keep_places() {
    let items = [lamp(LAMP), thing(THING)];
    let list = list([0, 0, 400_000], &items, false);
    let frame = build_frame_3d(&list, &list, 1.0, 1.0).unwrap();
    assert_eq!(frame.place_from(0, 1), None);
    assert_eq!(frame.place_from(0, 99), None);
}
