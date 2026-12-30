//! Vertices can be moved by any joint of a large skin, though a vertex of the engine numbers only 256 of them.

use assets3d::{Asset3dError, ModelAsset3d, SubmeshAsset3d};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// A row of loose triangles, with the joints and weights of all the corners of each.
struct Mesh {
    joints: usize,
    corners: Vec<([u16; 4], [f32; 4])>,
    skinned: bool,
}

fn push(bin: &mut Vec<u8>, views: &mut Vec<Value>, bytes: Vec<u8>) {
    views.push(json!({ "buffer": 0, "byteOffset": bin.len(), "byteLength": bytes.len() }));
    bin.extend(bytes);
    bin.resize(bin.len().next_multiple_of(4), 0);
}

fn floats(v: impl IntoIterator<Item = f32>) -> Vec<u8> {
    v.into_iter().flat_map(f32::to_le_bytes).collect()
}

impl Mesh {
    fn load(&self) -> Result<ModelAsset3d, Asset3dError> {
        let corners = 3 * self.corners.len();
        let place = |i: usize| [(i / 3) as f32 + [0.0, 0.5, 0.0][i % 3], (i % 3) as f32, 0.0];
        let each = || (0..corners).map(|i| self.corners[i / 3]);
        let (mut bin, mut views) = (Vec::new(), Vec::new());
        push(&mut bin, &mut views, floats((0..corners).flat_map(place)));
        let joints = each().flat_map(|c| c.0).flat_map(u16::to_le_bytes);
        push(&mut bin, &mut views, joints.collect());
        push(&mut bin, &mut views, floats(each().flat_map(|c| c.1)));
        let lifts = (0..corners).flat_map(|i| [0.0, i as f32, 0.0]);
        push(&mut bin, &mut views, floats(lifts));
        let mut body = json!({ "name": "body", "mesh": 0 });
        if self.skinned {
            body["skin"] = json!(0);
        }
        let mut nodes = vec![body];
        nodes.extend((0..self.joints).map(|_| json!({})));
        let part = json!({
            "attributes": { "POSITION": 0, "JOINTS_0": 1, "WEIGHTS_0": 2 },
            "targets": [{ "POSITION": 3 }],
        });
        // A second part that needs no joint past the first few, to see that it stays whole.
        let plain = json!({ "attributes": { "POSITION": 0 } });
        let root = json!({
            "asset": { "version": "2.0" },
            "buffers": [{ "byteLength": bin.len() }],
            "bufferViews": views,
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": corners, "type": "VEC3",
                  "min": [0, 0, 0], "max": [corners, 2, 0] },
                { "bufferView": 1, "componentType": 5123, "count": corners, "type": "VEC4" },
                { "bufferView": 2, "componentType": 5126, "count": corners, "type": "VEC4" },
                { "bufferView": 3, "componentType": 5126, "count": corners, "type": "VEC3" },
            ],
            "meshes": [{ "primitives": [part, plain] }],
            "nodes": nodes,
            "skins": [{ "joints": (1..=self.joints).collect::<Vec<_>>() }],
            "scene": 0,
            "scenes": [{ "nodes": (0..=self.joints).collect::<Vec<_>>() }],
        });
        let mut text = serde_json::to_vec(&root).unwrap();
        text.resize(text.len().next_multiple_of(4), b' ');
        let total = 28 + text.len() + bin.len();
        let head = [0x4654_6C67, 2, total as u32, text.len() as u32, 0x4E4F_534A];
        let mut out: Vec<u8> = head.into_iter().flat_map(u32::to_le_bytes).collect();
        out.extend(text);
        let head = [bin.len() as u32, 0x004E_4942];
        out.extend(head.into_iter().flat_map(u32::to_le_bytes));
        out.extend(bin);
        Ok(ModelAsset3d::from_glb_bytes(&out)?.0)
    }
}

/// Each triangle on its own joint, and a little on another.
fn on_all(joints: usize) -> Mesh {
    let corner = |i: usize| {
        let other = (i * 7 + 1) % joints;
        ([i as u16, other as u16, 0, 0], [0.75, 0.25, 0.0, 0.0])
    };
    Mesh {
        joints,
        corners: (0..joints).map(corner).collect(),
        skinned: true,
    }
}

/// The place of each corner in order, how far its morph lifts it, and the joints that move it with their weights.
type Corner = (f32, f32, BTreeSet<(u16, u32)>);

fn corners(part: &SubmeshAsset3d) -> Vec<Corner> {
    let corner = |&i: &u32| {
        let v = part.vertices[i as usize];
        let [a, b] = v.weights_unorm16x4;
        let weights = [a & 0xFFFF, a >> 16, b & 0xFFFF, b >> 16];
        let joints = v.joints_u8x4.to_le_bytes();
        let used = joints.into_iter().zip(weights).filter(|(_, w)| *w > 0);
        let used = used.map(|(j, w)| (part.bone_palette[usize::from(j)], w));
        let lift = part.morph_targets[0].pos_deltas[i as usize][1];
        (
            f32::from_bits(v.pos[0]).abs(),
            f32::from_bits(lift),
            used.collect(),
        )
    };
    part.indices.iter().map(corner).collect()
}

#[test]
fn every_corner_keeps_its_place_its_morph_and_its_joints() {
    for joints in [257, 300, 1000] {
        let mesh = on_all(joints);
        let model = mesh.load().unwrap();
        let (plain, parts) = model.submeshes.split_last().unwrap();
        assert!(parts.len() > 1);
        assert_eq!(plain.vertices.len(), 3 * joints);
        assert_eq!(model.sim.submesh_groups.len(), parts.len() + 1);
        for part in parts {
            assert!(part.bone_palette.len() <= 256);
            assert_eq!((part.name.as_str(), part.skin), ("body", Some(0)));
        }
        let wanted = (0..3 * joints).map(|i| {
            let (j, _) = mesh.corners[i / 3];
            let at = (i / 3) as f32 + [0.0, 0.5, 0.0][i % 3];
            (
                at,
                i as f32,
                BTreeSet::from([(j[0], 49_151), (j[1], 16_384)]),
            )
        });
        let found: Vec<Corner> = parts.iter().flat_map(corners).collect();
        assert_eq!(found, wanted.collect::<Vec<_>>());
    }
}

#[test]
fn a_mesh_whose_joints_all_have_small_numbers_stays_whole() {
    let mut mesh = on_all(256);
    mesh.joints = 300;
    // Without weight, a joint moves nothing, whatever its number.
    mesh.corners[5].0[3] = 299;
    let model = mesh.load().unwrap();
    assert_eq!(model.submeshes.len(), 2);
    let part = &model.submeshes[0];
    assert_eq!(part.bone_palette, (0..300).collect::<Vec<u16>>());
    assert_eq!(part.vertices.len(), 3 * 256);
    assert_eq!(part.vertices[15].joints_u8x4.to_le_bytes(), [5, 36, 0, 0]);
}

#[test]
fn a_mesh_can_hang_on_the_last_joint_of_the_largest_skin() {
    let mesh = Mesh {
        joints: 65_536,
        corners: vec![([65_535, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])],
        skinned: true,
    };
    let model = mesh.load().unwrap();
    let used = BTreeSet::from([(65_535, 65_535)]);
    assert!(corners(&model.submeshes[0]).iter().all(|c| c.2 == used));
    assert_eq!(model.submeshes[1].bone_palette.len(), 65_536);
}

#[test]
fn a_joint_that_the_skin_does_not_have_is_refused() {
    let mut mesh = on_all(300);
    mesh.corners[9].0[1] = 300;
    let found = mesh.load();
    assert!(matches!(found, Err(Asset3dError::InvalidSkin(_))));
    // A mesh without a skin has no use for the numbers.
    mesh.skinned = false;
    assert_eq!(mesh.load().unwrap().submeshes.len(), 2);
}
