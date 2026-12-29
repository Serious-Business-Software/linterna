//! Ground that can be dug lies where its definition put it, whatever the camera does between two ticks.

use fixed::{Angle, Fx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, CellSize3, DrawItem3d, DrawList3d, Field3, FieldDef3, FieldLook3d, Projection3d,
    Shape3,
};
use game::{Color, Rgba};
use render_core::frame3d::{FieldInstance3d, build_frame_3d};

fn at(x: i32, y: i32, z: i32) -> WorldPos3 {
    WorldPos3::from_units(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

fn field(origin: WorldPos3) -> Field3 {
    Field3::new(FieldDef3 {
        cell: CellSize3::Quarter,
        samples: [16; 3],
        origin,
        base: Shape3::ground(Fx::ONE),
        edited_chunks: 8,
    })
    .unwrap()
}

fn list(eye: WorldPos3, field: &Field3) -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let ahead = eye.offset(Vec3Fx::NEG_Z);
    list.set_camera(Camera3d::look_at(eye, ahead, Vec3Fx::Y, projection));
    let item = DrawItem3d::Field {
        field: field.clone(),
        look: FieldLook3d::colors(&[Color::Red]),
        cast_shadows: true,
    };
    list.push(7, item);
    list
}

#[test]
fn only_the_camera_moves() {
    let (here, there) = (field(at(4, 0, -8)), field(at(40, 0, -8)));
    // The camera walks 2 metres, and the old list had other ground at the same number.
    for before in [&here, &there] {
        let lists = [list(at(0, 0, 0), before), list(at(2, 0, 0), &here)];
        let frame = build_frame_3d(&lists[0], &lists[1], 0.5, 1.0).unwrap();
        let expected = FieldInstance3d {
            draw_id: 7,
            item_index: 0,
            cam_rel_pos: [3.0, 0.0, -8.0],
            cast_shadows: true,
        };
        assert_eq!(frame.fields, [expected]);
        assert!(frame.opaque_draws.is_empty());
    }
}

#[test]
fn a_material_without_a_color_takes_the_last_one() {
    let glass = Color::Rgba(Rgba::new(1, 2, 3, 40));
    let look = FieldLook3d::colors(&[Color::White, glass]);
    assert_eq!(look.color_of(0), Rgba::new(255, 255, 255, 255));
    for material in [1, 2, 255] {
        assert_eq!(look.color_of(material), Rgba::new(1, 2, 3, 255), "solid");
    }
    let none = FieldLook3d::colors(&[]).color_of(9);
    assert_eq!(none, Rgba::new(255, 255, 255, 255));
}
