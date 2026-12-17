//! Skeletal animation contract test 19 (rule 21): a mesh paired with the previous tick's mesh of the same id and
//! space moves each point by `t` when the sprite, frame, point count and indices match; otherwise, or when marked
//! `snap`, it draws its own points; the frame draws exactly those points; the draw list itself never changes.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Atlas, AtlasRect, AtlasSprite, DrawItem, DrawList, Rgba, Space, SpriteId, View};
use render::draw_list::camera_for_view;
use render::frame::{Frame, build_frame};
use render::interpolated_mesh_points;

static ATLAS: Atlas = Atlas {
    pages: &[include_bytes!("data/sprite-atlas.png")],
    rects: &[AtlasRect::new(0, 1, 1, 6, 6), AtlasRect::new(0, 1, 1, 6, 6)],
    sprites: &[AtlasSprite::new("box", 0, 2)],
};

const BOX: SpriteId = SpriteId::new(&ATLAS, 0);

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn mesh(x: i32, points: Vec<Vec2Fx>, frame: u16) -> DrawItem {
    let n = points.len();
    DrawItem::Mesh {
        origin: WorldPos::from_units(Fx::from_int(x), Fx::ZERO),
        sprite: BOX,
        frame,
        points,
        uvs: vec![[0, 0]; n],
        indices: vec![0, 1, 2],
        tint: Rgba::rgb(255, 255, 255),
        layer: 0,
    }
}

fn list(item: DrawItem, snap: bool) -> DrawList {
    let mut list = DrawList::default();
    list.push_in(Space::World, 7, snap, item);
    list
}

#[test]
fn matching_meshes_move_each_point_by_t() {
    let prev = list(mesh(0, vec![v(0, 0), v(4, 0), v(0, 4)], 0), false);
    let curr = list(mesh(10, vec![v(2, 0), v(4, 8), v(0, 4)], 0), false);
    let points = interpolated_mesh_points(&prev, &curr, 0, 0.25).expect("a mesh");
    assert_eq!(points, vec![[0.5, 0.0], [4.0, 2.0], [0.0, 4.0]]);
    assert_eq!(
        interpolated_mesh_points(&prev, &curr, 0, 1.0).expect("a mesh")[1],
        [4.0, 8.0]
    );
    // The frame draws those points around the origin, itself moved by t like any item.
    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(100),
    };
    let mut out = Frame::default();
    build_frame(&prev, &curr, 0.25, &camera_for_view(&view, 1.0), &mut out);
    let drawn: Vec<[f32; 2]> = out.textured.iter().map(|t| t.pos).collect();
    assert_eq!(drawn, vec![[3.0, 0.0], [6.5, 2.0], [2.5, 4.0]]);
    assert_eq!(
        curr,
        list(mesh(10, vec![v(2, 0), v(4, 8), v(0, 4)], 0), false)
    );
}

#[test]
fn other_shapes_and_snaps_draw_their_own_points() {
    let own = vec![[2.0, 0.0], [4.0, 8.0], [0.0, 4.0]];
    let curr = || mesh(10, vec![v(2, 0), v(4, 8), v(0, 4)], 0);
    let prev = list(mesh(0, vec![v(0, 0), v(4, 0), v(0, 4)], 0), false);
    let snapped = list(curr(), true);
    assert_eq!(
        interpolated_mesh_points(&prev, &snapped, 0, 0.5),
        Some(own.clone())
    );
    let other_frame = list(mesh(0, vec![v(0, 0), v(4, 0), v(0, 4)], 1), false);
    assert_eq!(
        interpolated_mesh_points(&other_frame, &list(curr(), false), 0, 0.5),
        Some(own.clone())
    );
    let more = list(mesh(0, vec![v(0, 0), v(4, 0), v(0, 4), v(1, 1)], 0), false);
    assert_eq!(
        interpolated_mesh_points(&more, &list(curr(), false), 0, 0.5),
        Some(own.clone())
    );
    let mut other_indices = mesh(0, vec![v(0, 0), v(4, 0), v(0, 4)], 0);
    if let DrawItem::Mesh { indices, .. } = &mut other_indices {
        *indices = vec![2, 1, 0];
    }
    let other_indices = list(other_indices, false);
    assert_eq!(
        interpolated_mesh_points(&other_indices, &list(curr(), false), 0, 0.5),
        Some(own.clone())
    );
    let mut screen = DrawList::default();
    screen.push_in(
        Space::Screen,
        7,
        false,
        mesh(0, vec![v(0, 0), v(4, 0), v(0, 4)], 0),
    );
    assert_eq!(
        interpolated_mesh_points(&screen, &list(curr(), false), 0, 0.5),
        Some(own)
    );
    assert_eq!(interpolated_mesh_points(&prev, &prev, 3, 0.5), None);
}
