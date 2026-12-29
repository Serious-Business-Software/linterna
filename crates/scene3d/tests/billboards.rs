use content::ContentSet;
use fixed::{Fx, Vec2Fx, WorldPos3};
use game::d3::{AlphaMode3d, BillboardMode, DrawItem3d, DrawList3d};
use game::{Atlas, AtlasRect, AtlasSprite, Color};
use scene3d::{Scene3d, Scene3dDoc};

#[test]
fn scene_draw_emits_resolved_billboards_with_world_transforms() {
    static ATLAS: Atlas = Atlas {
        pages: &[],
        rects: &[AtlasRect::new(0, 0, 0, 12, 16)],
        sprites: &[AtlasSprite::new("tree", 0, 1)],
    };
    let doc = Scene3dDoc::from_json_str(
        r#"{
            "nodes": {
                "group": { "pos": [4, 1, 8], "scale": [2, 3, 1] },
                "tree": {
                    "parent": "group",
                    "pos": [1, 2, -1],
                    "payload": { "kind": "Billboard", "sprite": "tree", "size": [2, 4] }
                },
                "sapling": {
                    "payload": { "kind": "Billboard", "sprite": "tree" }
                },
                "missing": {
                    "payload": { "kind": "Billboard", "sprite": "unknown" }
                }
            }
        }"#,
    )
    .unwrap();
    let mut scene = Scene3d::from_doc(&doc, ContentSet::empty_ref()).unwrap();
    scene.set_billboard_atlas(Some(&ATLAS));

    let mut out = DrawList3d::new();
    scene.draw(&mut out);

    assert_eq!(out.items().len(), 2, "only resolved sprites produce items");
    let item = |name| {
        let id = scene.node_by_name(name).unwrap().0;
        &out.items()
            .iter()
            .find(|(draw_id, _, _)| *draw_id == id)
            .unwrap()
            .2
    };
    assert_eq!(
        item("tree"),
        &DrawItem3d::Billboard {
            pos: WorldPos3::from_units(Fx::from_int(6), Fx::from_int(7), Fx::from_int(7)),
            size: Vec2Fx::new(Fx::from_int(4), Fx::from_int(12)),
            mode: BillboardMode::CylindricalY,
            sprite: ATLAS.sprite("tree").unwrap(),
            frame: 0,
            tint: Color::White,
            alpha_mode: AlphaMode3d::Mask { cutoff: 128 },
            cast_shadows: true,
        }
    );
    assert!(matches!(
        item("sapling"),
        DrawItem3d::Billboard { size, .. } if *size == Vec2Fx::new(Fx::ONE, Fx::ONE)
    ));
}
