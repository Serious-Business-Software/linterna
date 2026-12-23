use fixed::WorldPos3;
use game::StateHasher;
use scene3d::{
    ColliderKindDoc, MaterialDoc, NodeMeta, NodePayload, PrimitiveKind, Scene3d, Transform3d,
};

fn scene_hash(s: &Scene3d) -> fixed::StateHash {
    let mut h = StateHasher::new();
    s.hash_into(&mut h);
    h.finish()
}

#[test]
fn scene3d_hash_into_changes_on_payload_material_and_collider_edits() {
    let mut base = Scene3d::new(WorldPos3::ORIGIN);
    let id = base.spawn("crate_a", Transform3d::IDENTITY).unwrap();
    let h_empty = scene_hash(&base);

    base.set_meta(
        id,
        NodeMeta {
            payload: Some(NodePayload::Primitive {
                shape: PrimitiveKind::Box,
                size: None,
            }),
            material: None,
            collider: None,
        },
    )
    .unwrap();
    let h_payload = scene_hash(&base);
    assert_ne!(
        h_empty, h_payload,
        "payload change must change Scene3d hash"
    );

    base.set_meta(
        id,
        NodeMeta {
            payload: Some(NodePayload::Primitive {
                shape: PrimitiveKind::Box,
                size: None,
            }),
            material: Some(MaterialDoc {
                base_color: [220, 40, 40, 255],
                metallic: 0,
                roughness: 120,
                shading: None,
                double_sided: false,
            }),
            collider: None,
        },
    )
    .unwrap();
    let h_material = scene_hash(&base);
    assert_ne!(
        h_payload, h_material,
        "material change must change Scene3d hash"
    );

    base.set_meta(
        id,
        NodeMeta {
            payload: Some(NodePayload::Primitive {
                shape: PrimitiveKind::Box,
                size: None,
            }),
            material: Some(MaterialDoc {
                base_color: [220, 40, 40, 255],
                metallic: 0,
                roughness: 120,
                shading: None,
                double_sided: false,
            }),
            collider: Some(ColliderKindDoc::Static),
        },
    )
    .unwrap();
    let h_collider = scene_hash(&base);
    assert_ne!(
        h_material, h_collider,
        "collider change must change Scene3d hash"
    );
}
