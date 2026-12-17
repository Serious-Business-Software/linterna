//! Skeletal animation contract test 20 (rules 18, 21): a skeleton draws one mesh per visible slot, in draw order,
//! with ids `base + slot`; hidden, clear and unbound slots draw nothing; draw-order keys reorder items; the bones
//! view draws one line per bone; and the `layered` fixture, bound to a hand-made test atlas
//! (`tests/data/skeleton-atlas.png`), matches a golden capture.

use fixed::{Fx, WorldPos};
use game::{Atlas, AtlasRect, AtlasSprite, DrawIds, DrawItem, DrawList, Rgba, Space, View};
use skel::conformance::layered;
use skel::{Skeleton, SkeletonData, SkeletonId, TrackPlay};

static ATLAS: Atlas = Atlas {
    pages: &[include_bytes!("data/skeleton-atlas.png")],
    rects: &[
        AtlasRect::new(0, 0, 0, 8, 8),
        AtlasRect::new(0, 8, 0, 8, 8),
        AtlasRect::new(0, 16, 0, 8, 8),
        AtlasRect::new(0, 24, 0, 8, 8),
        AtlasRect::new(0, 32, 0, 8, 8),
        AtlasRect::new(0, 40, 0, 8, 8),
        AtlasRect::new(0, 48, 0, 8, 8),
    ],
    sprites: &[
        AtlasSprite::new("leg", 0, 1),
        AtlasSprite::new("body", 1, 1),
        AtlasSprite::new("head", 2, 2),
        AtlasSprite::new("arm", 4, 1),
        AtlasSprite::new("shadow", 5, 1),
        AtlasSprite::new("armor", 6, 1),
    ],
};

const WHITE: Rgba = Rgba::rgb(255, 255, 255);

fn bound() -> SkeletonData {
    let mut data = layered();
    data.bind(&|name| ATLAS.sprite(name))
        .expect("every sprite is in the atlas");
    data
}

fn at() -> WorldPos {
    WorldPos::from_units(Fx::from_int(1), Fx::ZERO)
}

fn drawn(sk: &Skeleton, first_id: u32) -> DrawList {
    let mut ids = DrawIds::new(first_id);
    let mut out = DrawList::default();
    sk.draw(
        &sk.pose(),
        at(),
        Space::World,
        false,
        3,
        WHITE,
        &mut ids,
        &mut out,
    );
    assert_eq!(ids.next_id(), first_id + 6, "one id per slot");
    out
}

fn slots(list: &DrawList, base: u32) -> Vec<u32> {
    list.items().iter().map(|(id, _, _)| id - base).collect()
}

#[test]
fn one_mesh_per_visible_slot_with_fixed_ids() {
    let id = SkeletonId::leak(bound());
    let mut sk = Skeleton::new(id, 0, 60, 0);
    let list = drawn(&sk, 40);
    // Slot 5 (`shadow`) shows nothing at setup.
    assert_eq!(slots(&list, 40), vec![0, 1, 2, 3, 4]);
    for (_, snap, item) in list.items() {
        let DrawItem::Mesh {
            origin,
            indices,
            tint,
            layer,
            uvs,
            points,
            ..
        } = item
        else {
            panic!("a mesh");
        };
        assert!(!snap);
        assert_eq!((*origin, *layer, *tint), (at(), 3, WHITE));
        assert_eq!((indices.len(), uvs.len(), points.len()), (6, 4, 4));
    }
    // Draw-order keys reorder the items; ids stay with their slots.
    sk.set(
        0,
        id.data().animation("hurt").expect("hurt"),
        TrackPlay::default(),
    );
    let hurt = drawn(&sk, 40);
    let order: Vec<u16> = sk.pose().draw_order.clone();
    let visible: Vec<u32> = order
        .iter()
        .map(|&s| u32::from(s))
        .filter(|s| slots(&hurt, 40).contains(s))
        .collect();
    assert_eq!(slots(&hurt, 40), visible);
    assert_ne!(
        slots(&hurt, 40),
        slots(&list, 40),
        "hurt reorders the slots"
    );
}

#[test]
fn hidden_clear_and_unbound_slots_draw_nothing() {
    let id = SkeletonId::leak(bound());
    let mut sk = Skeleton::new(id, 0, 60, 0);
    let head = id.data().slot("head").expect("head");
    sk.set_attachment(head, None);
    assert!(!slots(&drawn(&sk, 0), 0).contains(&3));
    let mut faded = bound();
    faded.slots[1].color = Rgba::new(255, 255, 255, 0);
    let faded = SkeletonId::leak(faded);
    assert!(!slots(&drawn(&Skeleton::new(faded, 0, 60, 0), 0), 0).contains(&1));
    let unbound = SkeletonId::leak(layered());
    assert!(
        drawn(&Skeleton::new(unbound, 0, 60, 0), 0)
            .items()
            .is_empty()
    );
}

#[test]
fn the_bones_view_draws_every_bone() {
    let id = SkeletonId::leak(bound());
    let sk = Skeleton::new(id, 0, 60, 0);
    let mut out = DrawList::default();
    sk.draw_bones(&sk.pose(), at(), 900, &mut out);
    let ids: Vec<u32> = out.items().iter().map(|(id, _, _)| *id).collect();
    assert_eq!(ids, vec![900, 901]);
    let DrawItem::Polyline { rings, .. } = &out.items()[0].2 else {
        panic!("bone lines");
    };
    assert_eq!(rings.len(), id.data().bones.len());
}

#[test]
fn the_layered_fixture_matches_the_golden_capture() {
    let id = SkeletonId::leak(bound());
    let mut sk = Skeleton::new(id, 0, 60, 0);
    let play = TrackPlay {
        looping: true,
        ..TrackPlay::default()
    };
    sk.set(0, id.data().animation("walk").expect("walk"), play);
    sk.advance(20, &mut Vec::new());
    let mut ids = DrawIds::new(1);
    let mut list = DrawList::default();
    let pose = sk.pose();
    sk.draw(
        &pose,
        WorldPos::from_units(Fx::ZERO, Fx::from_int(-2)),
        Space::World,
        false,
        0,
        WHITE,
        &mut ids,
        &mut list,
    );
    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(3),
    };
    let image = render::capture::Capturer::new()
        .expect("gpu")
        .capture(&list, &view, [192, 192])
        .expect("capture");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let actual = root.join("../../target/skeleton-layered-actual.png");
    image.write_png(&actual).expect("write the actual capture");
    let golden = std::fs::read(root.join("tests/data/skeleton-layered.png")).expect("the golden");
    let mut reader = png::Decoder::new(golden.as_slice())
        .read_info()
        .expect("a png");
    let mut px = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut px).expect("a frame");
    assert_eq!([info.width, info.height], [192, 192]);
    let off = image
        .pixels
        .chunks(4)
        .zip(px.chunks(4))
        .filter(|(a, b)| (0..4).any(|i| a[i].abs_diff(b[i]) > 3))
        .count();
    assert_eq!(
        off,
        0,
        "pixels off by more than 3; see {}",
        actual.display()
    );
}
