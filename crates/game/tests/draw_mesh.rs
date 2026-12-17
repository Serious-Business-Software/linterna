//! Skeletal animation contract test 17, its validation half (rule 20): a mesh draws only with one uv per point and
//! every index naming a point, a short last triangle is no reason to refuse it, and the draw list keeps its id,
//! space, clip, blend and material bookkeeping for meshes like any other item.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{MaterialId, MaterialUse};
use game::{
    Atlas, AtlasSprite, BlendMode, ClipRect, DrawItem, DrawList, Rgba, Space, SpriteId,
    mesh_is_drawable,
};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[],
    sprites: &[AtlasSprite::new("skin", 0, 1)],
};

const SKIN: SpriteId = SpriteId::new(&ATLAS, 0);

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn quad() -> (Vec<Vec2Fx>, Vec<[u16; 2]>, Vec<u16>) {
    let points = vec![v(0, 0), v(1, 0), v(1, 1), v(0, 1)];
    let uvs = vec![[0, 65535], [65535, 65535], [65535, 0], [0, 0]];
    (points, uvs, vec![0, 1, 2, 0, 2, 3])
}

fn mesh(layer: i8) -> DrawItem {
    let (points, uvs, indices) = quad();
    DrawItem::Mesh {
        origin: WorldPos::from_units(Fx::from_int(4), Fx::ZERO),
        sprite: SKIN,
        frame: 0,
        points,
        uvs,
        indices,
        tint: Rgba::rgb(255, 255, 255),
        layer,
    }
}

#[test]
fn malformed_meshes_are_refused() {
    let (points, uvs, indices) = quad();
    assert!(mesh_is_drawable(&points, &uvs, &indices));
    // Either winding, and a short last triangle, still draw.
    assert!(mesh_is_drawable(&points, &uvs, &[2, 1, 0, 0]));
    assert!(mesh_is_drawable(&points, &uvs, &[]));
    assert!(mesh_is_drawable(&[], &[], &[]));
    assert!(
        !mesh_is_drawable(&points, &uvs, &[0, 1, 4]),
        "an index past the points"
    );
    assert!(
        !mesh_is_drawable(&points, &uvs[..3], &indices),
        "a uv short"
    );
    let mut more = uvs.clone();
    more.push([0, 0]);
    assert!(!mesh_is_drawable(&points, &more, &indices), "a uv too many");
    assert!(!mesh_is_drawable(&[], &[], &[0]));
}

#[test]
fn the_draw_list_keeps_mesh_bookkeeping() {
    let mut list = DrawList::default();
    list.push(1, false, mesh(2));
    list.push_in(Space::Screen, 1, true, mesh(0));
    list.push_clipped(2, false, mesh(1), ClipRect::new(0, 0, 10, 10));
    list.push_blended(Space::World, 3, false, mesh(3), BlendMode::Add);
    let flash = MaterialUse::new(MaterialId::new("flash"), [Fx::ZERO; 4]);
    list.push_material(Space::World, 4, false, mesh(3), flash);
    assert_eq!(list.items().len(), 5);
    assert_eq!(list.space(1), Space::Screen);
    assert!(list.items()[1].1, "snap is kept");
    assert_eq!(list.clip(2), Some(ClipRect::new(0, 0, 10, 10)));
    assert_eq!(list.blend(3), BlendMode::Add);
    assert_eq!(list.material(4), Some(flash));
    assert!(
        list.duplicate_ids().is_empty(),
        "the same id in another space is no repeat"
    );
    list.push(1, false, mesh(5));
    assert_eq!(list.duplicate_ids(), vec![(Space::World, 1)]);
    let DrawItem::Mesh { layer, indices, .. } = &list.items()[5].2 else {
        panic!("a mesh");
    };
    assert_eq!((*layer, indices.len()), (5, 6));
}
