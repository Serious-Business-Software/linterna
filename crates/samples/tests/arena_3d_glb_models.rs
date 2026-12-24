#![cfg(feature = "d3")]

use agent::DynSession;
use agent::spatial3d::{SpatialRule3d, check_session_3d};
use linterna::assets3d::model::ModelAsset3d;
use linterna::d3::{DrawItem3d, DrawList3d, SpatialWorld3d};
use linterna::fixed::{Fx, Vec3Fx, WorldPos3};
use linterna::game::session::Session;
use linterna::game::{ContentSet, DrawList};
use linterna::scene3d::{Scene3d, Scene3dDoc};
use render::capture::Capturer;
use samples::arena_3d::{Arena3d, Arena3dConfig};
use samples::models::{BEACON_PROP, MODELS};

#[test]
fn scene3d_bind_models_wires_sockets_equipment_and_colliders() {
    let model = ModelAsset3d::decode_l3d(MODELS.blobs[0]).expect("packed beacon_prop.l3d decodes");
    let doc = Scene3dDoc::from_json_str(
        r#"{
  "nodes": {
    "floor": {
      "pos": ["9", "0.5", "13"],
      "scale": ["10", "1", "10"],
      "payload": { "kind": "Primitive", "shape": "Box" },
      "collider": "Static"
    },
    "beacon_prop": {
      "pos": ["9", "1", "13"],
      "payload": { "kind": "Model", "id": "beacon_prop" },
      "collider": "Dynamic"
    },
    "beacon_orb": {
      "parent": "beacon_prop",
      "pos": ["0", "0.25", "0"],
      "scale": ["0.5", "0.5", "0.5"],
      "payload": { "kind": "Primitive", "shape": "Sphere" },
      "collider": "Dynamic"
    }
  }
}"#,
    )
    .expect("valid scene doc");
    let mut scene = Scene3d::from_doc(&doc, ContentSet::empty_ref()).expect("load scene");
    scene.bind_models(&[model]);

    let beacon_id = scene.node_by_name("beacon_prop").expect("beacon_prop node");
    let orb_id = scene.node_by_name("beacon_orb").expect("beacon_orb node");
    let sock_id = scene
        .socket_node(beacon_id, "prop_top")
        .expect("prop_top socket child landmark spawned");
    scene
        .reparent(orb_id, Some(sock_id))
        .expect("reparent orb to socket");

    let (sock_pos, _, _) = scene.world_pose(sock_id).expect("socket pose");
    assert_eq!(
        WorldPos3::ORIGIN.delta_to(sock_pos).y,
        Fx::ratio(5, 2),
        "socket sits at 1.0 + 1.5 = 2.5"
    );
    let (orb_pos, _, _) = scene.world_pose(orb_id).expect("orb pose");
    assert_eq!(
        WorldPos3::ORIGIN.delta_to(orb_pos).y,
        Fx::ratio(11, 4),
        "orb rests at 2.5 + 0.25 = 2.75"
    );

    let mask_all = scene
        .equipment_mask(beacon_id)
        .expect("equipment mask populated");
    assert_eq!(mask_all & 0b11, 0b11, "base + lantern_trim groups enabled");

    let mut dl_all = DrawList3d::new();
    scene.draw_models(&mut dl_all, |id| {
        (id == "beacon_prop").then_some(BEACON_PROP)
    });
    let mesh_draws_all: Vec<_> = dl_all
        .items()
        .iter()
        .filter(|(_, _, it)| matches!(it, DrawItem3d::Mesh { .. }))
        .collect();
    assert!(
        !mesh_draws_all.is_empty(),
        "model node emits Mesh draw item"
    );

    assert!(scene.set_equipment_set(beacon_id, "lantern_trim", false));
    let mut dl_trimmed = DrawList3d::new();
    scene.draw_models(&mut dl_trimmed, |id| {
        (id == "beacon_prop").then_some(BEACON_PROP)
    });
    let submeshes: Vec<Option<u16>> = dl_trimmed
        .items()
        .iter()
        .filter_map(|(_, _, it)| match it {
            DrawItem3d::Mesh { submesh, .. } => Some(*submesh),
            _ => None,
        })
        .collect();
    assert_eq!(
        submeshes,
        vec![Some(0)],
        "only base group submesh 0 remains active"
    );

    let mut sp = SpatialWorld3d::new();
    scene.describe_spatial(&mut sp);
    let beacon_body = sp
        .bodies
        .iter()
        .find(|b| b.draw_id == beacon_id.0)
        .expect("extracted *-col bounds registered on beacon_prop draw_id");
    let bb = beacon_body.shape.bounds();
    assert_eq!(
        bb.min,
        Vec3Fx::new(Fx::ratio(17, 2), Fx::ONE, Fx::ratio(25, 2))
    );
    assert_eq!(
        bb.max,
        Vec3Fx::new(Fx::ratio(19, 2), Fx::ratio(5, 2), Fx::ratio(27, 2))
    );
}

#[test]
fn arena_3d_renders_textured_glb_prop_and_passes_spatial_check() {
    let session = Session::<Arena3d>::new(Arena3dConfig::default(), 7, 60).expect("init Arena3d");

    let mut sp = SpatialWorld3d::new();
    DynSession::spatial_3d(&session, &mut sp);
    assert!(
        sp.landmarks.iter().any(|l| l.name.contains("prop_top")),
        "Arena3d exposes Socket3d landmark in SpatialWorld3d"
    );

    let mut dl = DrawList3d::new();
    DynSession::draw_3d(&session, &mut dl);
    let prop_draw_id = dl
        .items()
        .iter()
        .find_map(|(id, _, it)| {
            matches!(it, DrawItem3d::Mesh { mesh, .. } if *mesh == BEACON_PROP).then_some(*id)
        })
        .expect("Arena3d draws packed BEACON_PROP glb mesh");

    let report = check_session_3d(
        &session,
        &[
            SpatialRule3d::Grounding {
                ids: Vec::new(),
                min_clearance: Some(-0.02),
                max_clearance: Some(0.05),
            },
            SpatialRule3d::Intersections {
                ids: Vec::new(),
                tolerance: Some(0.01),
            },
        ],
    )
    .expect("spatial_check succeeds");
    assert!(
        report.ok,
        "expected clean grounding/intersections, got {:?}",
        report.findings
    );

    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    let size = [320, 180];
    let ids = cap.capture_ids_3d(&dl, size).expect("capture object ids");
    let prop_pixels: Vec<usize> = ids
        .ids
        .iter()
        .enumerate()
        .filter_map(|(px, &id)| (id == Some(prop_draw_id)).then_some(px))
        .collect();
    assert!(
        prop_pixels.len() >= 120,
        "expected >= 120 screen pixels for beacon_prop, got {}",
        prop_pixels.len()
    );

    let beauty = cap
        .capture_3d(&dl, &DrawList::default(), size)
        .expect("capture beauty");
    let unique_colors: std::collections::BTreeSet<[u8; 3]> = prop_pixels
        .iter()
        .map(|&px| {
            [
                beauty.pixels[px * 4],
                beauty.pixels[px * 4 + 1],
                beauty.pixels[px * 4 + 2],
            ]
        })
        .collect();
    assert!(
        unique_colors.len() >= 2,
        "expected textured variation across beacon_prop pixels, got {unique_colors:?}"
    );
}
