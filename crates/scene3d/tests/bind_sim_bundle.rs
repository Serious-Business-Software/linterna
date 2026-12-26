use assets3d::{
    AuthoredForward, ColliderTag3d, EquipmentSet3d, ExtractedCollider3d, L3dSimBundle,
    ModelAsset3d, ModelSimData, Socket3d, decode_sim0, encode_sim0,
};
use fixed::{Aabb3, Angle, Fx, QuatFx, Vec3Fx};
use game::ContentSet;
use game::StateHasher;
use game::d3::{DrawList3d, Mesh3dId, ModelPack, SpatialWorld3d};
use scene3d::{Scene3d, Scene3dDoc};

static TEST_PACK: ModelPack = ModelPack { blobs: &[] };

fn sample_model() -> ModelAsset3d {
    let sim = ModelSimData {
        authored_forward: AuthoredForward::NegZ,
        bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::splat(Fx::from_int(2))),
        sockets: vec![
            Socket3d {
                name: "hand/r~grip".into(),
                bone: None,
                local_pos: Vec3Fx::new(Fx::ratio(1, 2), Fx::ratio(3, 2), Fx::ZERO),
                local_rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(45)),
            },
            Socket3d {
                name: "back_holster".into(),
                bone: None,
                local_pos: Vec3Fx::new(Fx::ZERO, Fx::ONE, Fx::ratio(-1, 2)),
                local_rot: QuatFx::IDENTITY,
            },
        ],
        equipment_sets: vec![
            EquipmentSet3d {
                id: "armor_base".into(),
                parts: vec!["chest".into()],
                group: 0,
            },
            EquipmentSet3d {
                id: "armor_trim".into(),
                parts: vec!["pauldron".into()],
                group: 1,
            },
        ],
        submesh_groups: vec![0, 1],
        colliders: vec![
            ExtractedCollider3d {
                name: "armor-col".into(),
                kind: ColliderTag3d::Convex,
                aabb: Aabb3::from_center_half_extents(
                    Vec3Fx::new(Fx::ZERO, Fx::ONE, Fx::ZERO),
                    Vec3Fx::new(Fx::ratio(1, 2), Fx::ONE, Fx::ratio(1, 2)),
                ),
                hull_points: Vec::new(),
            },
            ExtractedCollider3d {
                name: "armor-trigger".into(),
                kind: ColliderTag3d::Trigger,
                aabb: Aabb3::from_center_half_extents(
                    Vec3Fx::new(Fx::ZERO, Fx::ONE, Fx::ZERO),
                    Vec3Fx::splat(Fx::ratio(3, 2)),
                ),
                hull_points: Vec::new(),
            },
        ],
    };
    ModelAsset3d {
        fingerprint: [0x3C; 32],
        sim,
        submeshes: Vec::new(),
        materials: Vec::new(),
        textures: Vec::new(),
        skins: Vec::new(),
        clips: Vec::new(),
    }
}

fn scene_doc() -> Scene3dDoc {
    Scene3dDoc::from_json_str(
        r#"{
  "nodes": {
    "armor_node": {
      "pos": ["2", "1", "3"],
      "payload": { "kind": "Model", "id": "armor_trim" }
    },
    "indexed_node": {
      "pos": ["8", "0", "4"],
      "payload": { "kind": "Model", "id": "0" },
      "collider": "None"
    }
  }
}"#,
    )
    .expect("valid scene doc")
}

fn scene_hash(scene: &Scene3d) -> fixed::StateHash {
    let mut h = StateHasher::new();
    scene.hash_into(&mut h);
    h.finish()
}

#[test]
fn bind_sim_matches_bind_models_for_sockets_colliders_and_equipment() {
    let model = sample_model();
    let bundle = decode_sim0(&encode_sim0(&L3dSimBundle {
        sim_fingerprint: model.fingerprint,
        sim: model.sim.clone(),
        skins: Vec::new(),
        clips: Vec::new(),
        morph_count: 0,
        default_morph_weights: Vec::new(),
    }))
    .expect("sim0 round-trip");

    let doc = scene_doc();
    let mut by_model = Scene3d::from_doc(&doc, ContentSet::empty_ref()).expect("load model scene");
    let mut by_sim = Scene3d::from_doc(&doc, ContentSet::empty_ref()).expect("load sim scene");
    by_model.bind_models(&[model]);
    by_sim.bind_sim(&[bundle]);

    assert_eq!(by_sim, by_model);
    assert_eq!(scene_hash(&by_sim), scene_hash(&by_model));

    let armor_m = by_model.node_by_name("armor_node").expect("armor_node");
    let armor_s = by_sim.node_by_name("armor_node").expect("armor_node");
    assert!(by_sim.socket_node(armor_s, "hand/r~grip").is_some());
    assert!(by_sim.socket_node(armor_s, "back_holster").is_some());
    assert_eq!(by_sim.equipment_mask(armor_s), Some(0b11));

    let mut sp_m = SpatialWorld3d::new();
    let mut sp_s = SpatialWorld3d::new();
    by_model.describe_spatial(&mut sp_m);
    by_sim.describe_spatial(&mut sp_s);
    assert_eq!(sp_s, sp_m);
    assert_eq!(sp_s.bodies.len(), 2);
    assert_eq!(sp_s.landmarks.len(), 4);

    let mesh = Mesh3dId {
        pack: &TEST_PACK,
        index: 0,
    };
    let mut dl_m = DrawList3d::new();
    let mut dl_s = DrawList3d::new();
    by_model.draw_models(&mut dl_m, |_| Some(mesh));
    by_sim.draw_models(&mut dl_s, |_| Some(mesh));
    assert_eq!(dl_s.items(), dl_m.items());

    assert!(by_model.set_equipment_set(armor_m, "armor_trim", false));
    assert!(by_sim.set_equipment_set(armor_s, "armor_trim", false));
    assert_eq!(
        by_sim.equipment_mask(armor_s),
        by_model.equipment_mask(armor_m)
    );

    let mut dl_m_trim = DrawList3d::new();
    let mut dl_s_trim = DrawList3d::new();
    by_model.draw_models(&mut dl_m_trim, |_| Some(mesh));
    by_sim.draw_models(&mut dl_s_trim, |_| Some(mesh));
    assert_eq!(dl_s_trim.items(), dl_m_trim.items());
}

#[test]
fn bind_named_sim_only_binds_matching_model_id() {
    let model = sample_model();
    let bundle = L3dSimBundle {
        sim_fingerprint: model.fingerprint,
        sim: model.sim.clone(),
        skins: Vec::new(),
        clips: Vec::new(),
        morph_count: 0,
        default_morph_weights: Vec::new(),
    };
    let doc = Scene3dDoc::from_json_str(
        r#"{
  "nodes": {
    "beacon": {
      "pos": ["1", "0", "2"],
      "payload": { "kind": "Model", "id": "beacon_prop" }
    },
    "other": {
      "pos": ["5", "0", "2"],
      "payload": { "kind": "Model", "id": "other_prop" }
    }
  }
}"#,
    )
    .expect("valid scene doc");
    let mut by_model = Scene3d::from_doc(&doc, ContentSet::empty_ref()).expect("load model scene");
    let mut by_sim = Scene3d::from_doc(&doc, ContentSet::empty_ref()).expect("load sim scene");
    by_model.bind_named_models(&[("beacon_prop", &model)]);
    by_sim.bind_named_sim(&[("beacon_prop", &bundle)]);

    assert_eq!(by_sim, by_model);
    assert_eq!(scene_hash(&by_sim), scene_hash(&by_model));

    let beacon_id = by_sim.node_by_name("beacon").expect("beacon");
    let other_id = by_sim.node_by_name("other").expect("other");
    assert_eq!(by_sim.equipment_mask(beacon_id), Some(0b11));
    assert!(by_sim.socket_node(beacon_id, "back_holster").is_some());
    assert_eq!(by_sim.equipment_mask(other_id), None);
    assert!(by_sim.bound_model(other_id).is_none());
    assert!(by_sim.socket_node(other_id, "back_holster").is_none());

    let mut sp = SpatialWorld3d::new();
    by_sim.describe_spatial(&mut sp);
    assert!(sp.bodies.iter().any(|b| b.draw_id == beacon_id.0));
    assert!(!sp.bodies.iter().any(|b| b.draw_id == other_id.0));
}
