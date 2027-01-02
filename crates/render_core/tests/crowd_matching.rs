//! An item moves on from the first one of its kind that had its number, whatever the order of the two lists.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::Color;
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Material3d, Mesh3dId, ModelPack, Pose3d, Primitive3d,
    Projection3d,
};
use render_core::frame3d::{DrawKind3d, build_frame_3d};

static PACK: ModelPack = ModelPack { blobs: &[] };

/// A number, a place along x, and what is drawn there.
type Item = (u32, i32, Kind);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Box,
    Model,
    /// A box that appears in its place at once.
    Snapped,
}
use Kind::{Box, Model, Snapped};

fn list_of(items: &[Item]) -> DrawList3d {
    let mut list = DrawList3d::new();
    let ahead = WorldPos3::ORIGIN.offset(Vec3Fx::Z * Fx::from_int(-5));
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ONE,
        far: Fx::from_int(100),
    };
    let camera = Camera3d::look_at(WorldPos3::ORIGIN, ahead, Vec3Fx::Y, projection);
    list.set_camera(camera);
    for &(id, x, kind) in items {
        let pose = Pose3d {
            pos: ahead.offset(Vec3Fx::X * Fx::from_int(x)),
            rot: QuatFx::IDENTITY,
        };
        let shape = DrawItem3d::Primitive {
            pose,
            scale: Vec3Fx::ONE,
            shape: Primitive3d::Box,
            material: Material3d::pbr(Color::Red),
            cast_shadows: false,
        };
        let model = DrawItem3d::Mesh {
            pose,
            scale: Vec3Fx::ONE,
            mesh: Mesh3dId {
                pack: &PACK,
                index: 0,
            },
            submesh: None,
            material_override: None,
            cast_shadows: false,
        };
        match kind {
            Box => list.push(id, shape),
            Model => list.push(id, model),
            Snapped => list.push_snapped(id, shape),
        }
    }
    list
}

/// Compares where each item is halfway with the rule, which looks through the whole list before.
fn check(before: &[Item], now: &[Item]) {
    let frame = build_frame_3d(&list_of(before), &list_of(now), 0.5, 1.0).unwrap();
    assert_eq!(frame.opaque_draws.len(), now.len());
    for draw in &frame.opaque_draws {
        let (id, x, kind) = now[draw.item_index as usize];
        let model = matches!(draw.kind, DrawKind3d::Mesh { .. });
        assert_eq!((draw.draw_id, model), (id, kind == Model));
        let first = before
            .iter()
            .find(|b| b.0 == id && (b.2 == Model) == (kind == Model))
            .filter(|_| kind != Snapped);
        let halfway = first.map_or(x as f32, |b| (b.1 + x) as f32 / 2.0);
        assert_eq!(draw.cam_rel_pos[0], halfway, "{id} of {now:?}");
    }
}

#[test]
fn growing_numbers_with_gaps() {
    let before = [(1, 0, Box), (3, 2, Box), (5, 4, Box), (7, 6, Box)];
    check(
        &before,
        &[(2, 8, Box), (3, 8, Box), (7, 8, Box), (9, 8, Box)],
    );
    check(&before, &[(7, 20, Box)]);
    check(&before, &[]);
    check(&[], &before);
}

#[test]
fn growing_numbers_with_other_kinds_and_cuts() {
    let before = [(1, 0, Box), (2, 2, Model), (4, 4, Box), (6, 6, Model)];
    let now = [
        (1, 8, Model),
        (2, 10, Model),
        (4, 8, Snapped),
        (6, 0, Box),
        (7, 8, Box),
    ];
    check(&before, &now);
}

#[test]
fn numbers_that_repeat_or_jump_back() {
    let jumps = [(3, 2, Box), (1, 4, Box), (3, 6, Box)];
    let repeats = [(1, 2, Model), (1, 4, Box), (1, 6, Box), (3, 20, Box)];
    let grows = [(1, 8, Box), (3, 10, Box)];
    for (before, now) in [
        (&jumps[..], &grows[..]),
        (&grows, &jumps),
        (&repeats, &grows),
        (&grows, &repeats),
        (&jumps, &repeats),
        (&repeats, &repeats),
    ] {
        check(before, now);
    }
}

/// A picture that stands still is made from one list twice.
#[test]
fn a_list_with_itself() {
    for (items, expected) in [
        (
            vec![(1, 2, Box), (2, 4, Model), (5, 6, Snapped)],
            [2.0, 4.0, 6.0],
        ),
        (vec![(5, 2, Box), (2, 4, Box), (5, 6, Box)], [2.0, 4.0, 4.0]),
    ] {
        let list = list_of(&items);
        let frame = build_frame_3d(&list, &list, 0.5, 1.0).unwrap();
        for draw in &frame.opaque_draws {
            let x = expected[draw.item_index as usize];
            assert_eq!(draw.cam_rel_pos[0], x, "{items:?}");
        }
    }
}
