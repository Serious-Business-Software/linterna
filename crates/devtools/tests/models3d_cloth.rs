//! `cargo xtask assets` carries the cloth of a model into its pack, warns of pins inside colliders, and stops at a cloth that no
//! game could wear. A game needs nothing but the pack to have it (cloth contract, CLO-29, CLO-30, CLO-33 and CLO-36).

use assets3d::{
    BodyRules3d, CLOTH_TAG, ClothRules3d, JOINT_RULES_TAG, L3dSimBundle, L3dView, ModelAsset3d,
};
use devtools::models3d_pack::{L3d2Profile, ModelSpec, PackedModel, pack_models_with_profile};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::Pose3d;
use serde_json::{Value, json};
use skel3d::{ClothRig3d, ClothState3d, ClothWorld3d, SkeletonData3d};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

fn glb(root: &Value) -> Vec<u8> {
    let mut text = root.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut out = b"glTF".to_vec();
    for word in [2, 20 + text.len() as u32, text.len() as u32, 0x4E4F_534A] {
        out.extend(word.to_le_bytes());
    }
    out.extend(text);
    out
}

/// The name, the parent's name, the place and the extras of a node.
type Node = (String, String, [f64; 3], Value);

/// A hip with a thigh whose collider is `thick`, a closed skirt of six rows of two bones round both, and a ribbon on the hem.
fn dancer(thick: f64) -> Vec<Node> {
    let collider = json!({"collider": {"radius": thick, "to": [0, -0.5, 0], "groups": [1]}});
    let mut nodes = vec![
        ("hip".to_owned(), String::new(), [0.0, 1.0, 0.0], json!({})),
        (
            "thigh".to_owned(),
            "hip".to_owned(),
            [0.0, -0.05, 0.0],
            collider,
        ),
    ];
    let places = [
        (0.0, 0.3),
        (0.26, 0.15),
        (0.26, -0.15),
        (0.0, -0.3),
        (-0.26, -0.15),
        (-0.26, 0.15),
    ];
    let tops = ["skirt0", "skirt1", "skirt2", "skirt3", "skirt4", "skirt5"];
    for (row, ((x, z), top)) in places.into_iter().zip(tops).enumerate() {
        let mut cloth = json!({"sheet": "skirt", "row": row, "out": [x, 0, z]});
        if row == 0 {
            cloth["settings"] =
                json!({"closed": true, "radius": 0.02, "back": [0.04, 0.05], "groups": [1]});
        }
        nodes.push((
            top.to_owned(),
            "hip".to_owned(),
            [x, 0.0, z],
            json!({ "cloth": cloth }),
        ));
        let end = json!({"cloth": {"sheet": "skirt", "row": row}});
        nodes.push((format!("{top}_end"), top.to_owned(), [0.0, -0.25, 0.0], end));
    }
    let settings =
        json!({"radius": 0.02, "back": [0.04, 0.05], "hertz": [2, 2], "drag": 0.4, "gravity": 10});
    let ribbon = json!({"cloth": {"sheet": "bow", "row": 0, "out": [0, 0, 1], "tail": [0, -0.2, 0], "settings": settings}});
    nodes.push((
        "ribbon".to_owned(),
        "skirt0".to_owned(),
        [0.0, -0.25, 0.0],
        ribbon,
    ));
    nodes
}

/// The file with its nodes and with the joints of its skin in these orders.
fn file(nodes: &[Node], order: &[usize], joints: &[usize]) -> Vec<u8> {
    let place = |i: usize| order.iter().position(|&o| o == i).unwrap();
    let node = |&i: &usize| {
        let (name, _, at, linterna) = &nodes[i];
        let below = (0..nodes.len()).filter(|&j| nodes[j].1 == *name).map(place);
        let below: Vec<usize> = below.collect();
        json!({"name": name, "children": below, "translation": at, "extras": {"linterna": linterna}})
    };
    glb(&json!({
        "asset": {"version": "2.0", "extras": {"renderForward": "-Z"}},
        "scenes": [{"nodes": [place(0)]}],
        "nodes": order.iter().map(node).collect::<Vec<_>>(),
        "skins": [{"joints": joints.iter().map(|&j| place(j)).collect::<Vec<_>>()}],
    }))
}

/// In the order of the list, with the joints from the last to the first, so that the packer has to turn them round.
fn turned(nodes: &[Node]) -> Vec<u8> {
    let order: Vec<usize> = (0..nodes.len()).collect();
    let joints: Vec<usize> = order.iter().copied().rev().collect();
    file(nodes, &order, &joints)
}

fn pack(bytes: &[u8]) -> Result<PackedModel, String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("linterna_cloth_{}_{next}", std::process::id());
    let dir: PathBuf = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("dancer.glb"), bytes).unwrap();
    let models = BTreeMap::from([("dancer".to_owned(), ModelSpec::Path("dancer.glb".into()))]);
    let packed = pack_models_with_profile(&dir, &models, L3d2Profile::Portable);
    std::fs::remove_dir_all(&dir).unwrap();
    let packed = packed.map_err(|e| format!("{e:#}"))?;
    Ok(packed.into_iter().next().unwrap())
}

fn packed(nodes: &[Node]) -> Vec<u8> {
    pack(&turned(nodes)).unwrap().l3d
}

fn fingerprint(bytes: &[u8]) -> [u8; 32] {
    L3dSimBundle::decode(bytes).unwrap().sim_fingerprint
}

#[test]
fn rows_follow_their_joints_into_the_pack() {
    let bytes = packed(&dancer(0.1));
    let sim = L3dSimBundle::decode(&bytes).unwrap();
    let cloth = ClothRules3d::decode(&bytes).unwrap();
    assert_eq!(cloth.joints, 15);
    let name = |joint: u16| sim.skins[0].joints[usize::from(joint)].name.clone();
    let rows = |sheet: usize| {
        let rows = cloth.sheets[sheet].rows.iter();
        rows.map(|r| (name(r.first), name(r.last)))
            .collect::<Vec<_>>()
    };
    // The sheets by name: the bow and then the skirt.
    assert_eq!(rows(0), [("ribbon".to_owned(), "ribbon".to_owned())]);
    let skirt: Vec<_> = (0..6)
        .map(|r| (format!("skirt{r}"), format!("skirt{r}_end")))
        .collect();
    assert_eq!(rows(1), skirt);
    assert_eq!([0, 1].map(|s| cloth.sheets[s].closed), [false, true]);
}

#[test]
fn one_model_is_one_pack_whatever_order_its_nodes_have() {
    let nodes = dancer(0.1);
    let first = packed(&nodes);
    assert_eq!(packed(&nodes), first);
    let joints: Vec<usize> = (0..nodes.len()).rev().collect();
    let chunks = |bytes: &[u8]| {
        let view = L3dView::parse(bytes).unwrap();
        [CLOTH_TAG, JOINT_RULES_TAG, *b"SIM0"]
            .map(|tag| view.chunk_bytes(tag).unwrap().into_owned())
    };
    for step in [2, 4, 7, 11, 14] {
        let order: Vec<usize> = (0..nodes.len())
            .map(|i| (i * step + 3) % nodes.len())
            .collect();
        let other = pack(&file(&nodes, &order, &joints)).unwrap().l3d;
        assert_eq!(chunks(&other), chunks(&first), "{order:?}");
        assert_eq!(fingerprint(&other), fingerprint(&first));
    }
}

#[test]
fn only_the_cloth_and_the_fingerprint_are_new() {
    let mut bare = dancer(0.1);
    for node in &mut bare {
        node.3.as_object_mut().unwrap().remove("cloth");
    }
    let (with, bare) = (packed(&dancer(0.1)), packed(&bare));
    let [a, b] = [&with, &bare].map(|bytes| L3dView::parse(bytes).unwrap());
    assert!(a.chunk_entry(CLOTH_TAG).is_some() && b.chunk_entry(CLOTH_TAG).is_none());
    assert_eq!(a.header().chunk_count, b.header().chunk_count + 1);
    // What does not know cloth gets the same model.
    assert_eq!(
        BodyRules3d::decode(&with).unwrap(),
        BodyRules3d::decode(&bare).unwrap()
    );
    let sim = |bytes: &[u8]| L3dSimBundle {
        sim_fingerprint: [0; 32],
        ..L3dSimBundle::decode(bytes).unwrap()
    };
    assert_eq!(sim(&with), sim(&bare));
    assert!(ModelAsset3d::decode_l3d(&with).is_ok());
    assert_ne!(fingerprint(&with), fingerprint(&bare));
    // One number of one sheet is another model.
    let mut other = dancer(0.1);
    other[2].3["cloth"]["settings"]["swing"] = json!(91);
    assert_ne!(fingerprint(&packed(&other)), fingerprint(&with));
}

#[test]
fn a_pin_inside_a_collider_is_a_warning() {
    assert_eq!(pack(&turned(&dancer(0.1))).unwrap().warnings, [""; 0]);
    // 0.28 and the 0.02 of the cloth reach 0.3 at most, and the top of the thigh is 0.05 lower than the pins.
    assert_eq!(pack(&turned(&dancer(0.28))).unwrap().warnings, [""; 0]);
    let thick = pack(&turned(&dancer(0.29))).unwrap().warnings;
    assert_eq!(thick.len(), 6, "{thick:?}");
    for (row, warning) in thick.iter().enumerate() {
        for part in ["model dancer: ", &format!("\"skirt{row}\""), "\"thigh\""] {
            assert!(warning.contains(part), "{warning}");
        }
    }
    // A group that does not push the cloth is no matter.
    let mut other = dancer(0.29);
    other[1].3["collider"]["groups"] = json!([2]);
    assert_eq!(pack(&turned(&other)).unwrap().warnings, [""; 0]);
}

#[test]
fn a_cloth_that_no_game_could_wear_stops_the_pack() {
    let why = |change: &dyn Fn(&mut Vec<Node>)| {
        let mut nodes = dancer(0.1);
        change(&mut nodes);
        pack(&turned(&nodes)).unwrap_err()
    };
    let has = |said: String, parts: &[&str]| {
        for part in parts {
            assert!(said.contains(part), "{said}");
        }
    };
    let thin = why(&|n| n[2].3["cloth"]["settings"]["radius"] = json!(5));
    has(
        thin,
        &["model dancer", "\"skirt0\"", "radius is not from 0 to 4"],
    );
    // What only the skeleton can tell: a bone without a length, and a collider that the cloth would move.
    let flat = why(&|n| n[5].2 = [0.0; 3]);
    has(flat, &["model dancer", "\"skirt1\"", "has no length"]);
    let ball = json!({"collider": {"radius": 0.1}});
    let below = why(&|n| {
        n.push((
            "bell".into(),
            "ribbon".into(),
            [0.0, -0.3, 0.0],
            ball.clone(),
        ))
    });
    has(
        below,
        &["model dancer", "\"bell\"", "is moved by the cloth"],
    );
    // 64 rows of 16 bones have 17 points each.
    let many = why(&|n| {
        n.truncate(1);
        for sheet in 0..64 {
            let mut over = "hip".to_owned();
            for link in 0..16 {
                let mut cloth = json!({"sheet": format!("{sheet:02}"), "row": 0});
                if link == 0 {
                    cloth["out"] = json!([0, 0, 1]);
                    cloth["settings"] = json!({"radius": 0, "back": [0, 0]});
                }
                let name = format!("{sheet:02}_{link}");
                let link = json!({ "cloth": cloth });
                n.push((name.clone(), over, [0.0, -0.1, 0.0], link));
                over = name;
            }
        }
    });
    has(many, &["model dancer", "\"60_0\"", "at most 1024 points"]);
}

/// How far the front of the hem is from the hip after two seconds in which the thigh kicks forward.
fn front_of_hem(bytes: &[u8]) -> Fx {
    // All that a game has to do, with nothing but the bytes of the pack.
    let rig = SkeletonData3d::from_sim(&L3dSimBundle::decode(bytes).unwrap()).unwrap();
    let (cloth, body) = (
        ClothRules3d::decode(bytes).unwrap(),
        BodyRules3d::decode(bytes).unwrap(),
    );
    let cloth = ClothRig3d::from_rules(&rig, 60, &cloth, &body).unwrap();
    let mut state = ClothState3d::new();
    let mut pose = rig.setup_pose_eval();
    let thigh = usize::from(rig.bone_id("thigh").unwrap().0);
    let root = Pose3d {
        pos: WorldPos3::ORIGIN,
        rot: QuatFx::IDENTITY,
    };
    for tick in 0..120 {
        pose = rig.setup_pose_eval();
        let raised = Angle::from_degrees((tick - 30).clamp(0, 60));
        let back = QuatFx::from_axis_angle(Vec3Fx::X, raised).conjugate();
        pose.local[thigh].rot = back;
        cloth.step(&mut state, root, &mut pose, ClothWorld3d::default());
    }
    pose.world_pos(rig.bone_id("ribbon").unwrap()).z
}

#[test]
fn a_collider_from_the_file_pushes_the_cloth_of_the_file() {
    let pushed = front_of_hem(&packed(&dancer(0.1)));
    let mut apart = dancer(0.1);
    apart[1].3["collider"]["groups"] = json!([2]);
    let free = front_of_hem(&packed(&apart));
    assert!(pushed > free + Fx::ratio(1, 20), "{pushed:?} {free:?}");
}
