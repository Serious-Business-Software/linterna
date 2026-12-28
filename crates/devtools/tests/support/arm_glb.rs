//! A model to hang splats on: an upright strip of 3 units with a lower and an upper bone, whose file lists the upper one
//! first and puts both under a node of its own.
#![allow(dead_code)]

use serde_json::{Value, json};

/// How the file is made.
#[derive(Clone, Copy)]
pub struct Arm {
    /// Where the node over both bones is.
    pub root: [f32; 3],
    /// The size of the upper bone at rest.
    pub squash: [f32; 3],
    /// Bones that move nothing, besides the two.
    pub more: usize,
    pub skin: bool,
}

pub const ARM: Arm = Arm {
    root: [0.0, 0.5, 0.0],
    squash: [1.0; 3],
    more: 0,
    skin: true,
};

/// The upper bone starts here, above the lower one.
pub const ELBOW: f32 = 1.5;

fn push(bin: &mut Vec<u8>, views: &mut Vec<Value>, bytes: Vec<u8>) -> usize {
    views.push(json!({ "buffer": 0, "byteOffset": bin.len(), "byteLength": bytes.len() }));
    bin.extend(bytes);
    bin.resize(bin.len().next_multiple_of(4), 0);
    views.len() - 1
}

fn floats(v: impl IntoIterator<Item = f32>) -> Vec<u8> {
    v.into_iter().flat_map(f32::to_le_bytes).collect()
}

impl Arm {
    /// The bytes of the `.glb`. The strip is 0.4 wide and stands on the lower bone. It hangs on that one up to the elbow and
    /// on the upper one from there, and half on each just at it.
    pub fn glb(self) -> Vec<u8> {
        let (mut bin, mut views) = (Vec::new(), Vec::new());
        let rows = 7;
        let at = |i: usize| [(i % 2) as f32 * 0.4 - 0.2, (i / 2) as f32 * 0.5, 0.0];
        let count = 2 * rows;
        let places = push(&mut bin, &mut views, floats((0..count).flat_map(at)));
        let tri = |r: usize| [2 * r, 2 * r + 1, 2 * r + 3, 2 * r, 2 * r + 3, 2 * r + 2];
        let indices = (0..rows - 1).flat_map(tri);
        let indices: Vec<u8> = indices.flat_map(|i| (i as u16).to_le_bytes()).collect();
        let triangles = push(&mut bin, &mut views, indices);
        // Joint 0 is the upper bone.
        let joints = push(&mut bin, &mut views, [0u8, 1, 0, 0].repeat(count));
        let upper = |i| match at(i)[1] {
            y if y < ELBOW => 0.0,
            y if y > ELBOW => 1.0,
            _ => 0.5,
        };
        let weights = (0..count).flat_map(|i| [upper(i), 1.0 - upper(i), 0.0, 0.0]);
        let weights = push(&mut bin, &mut views, floats(weights));
        let back = |up: f32| {
            let mut m = [0.0f32; 16];
            [0, 5, 10, 15].into_iter().for_each(|k| m[k] = 1.0);
            m[13] = -up;
            m
        };
        let all = [back(ELBOW), back(0.0)].into_iter();
        let all = all.chain((0..self.more).map(|_| back(0.0)));
        let inverse = push(&mut bin, &mut views, floats(all.flatten()));
        let bones = 2 + self.more;
        let mut mesh = json!({ "attributes": { "POSITION": 0 }, "indices": 1, "material": 0 });
        let mut nodes = vec![json!({ "name": "body", "mesh": 0 })];
        let mut root = json!({
            "asset": { "version": "2.0" },
            "buffers": [{ "byteLength": bin.len() }],
            "bufferViews": views,
            "accessors": [
                { "bufferView": places, "componentType": 5126, "count": count, "type": "VEC3",
                  "min": [-0.2, 0.0, 0.0], "max": [0.2, 3.0, 0.0] },
                { "bufferView": triangles, "componentType": 5123, "count": 6 * (rows - 1), "type": "SCALAR" },
                { "bufferView": joints, "componentType": 5121, "count": count, "type": "VEC4" },
                { "bufferView": weights, "componentType": 5126, "count": count, "type": "VEC4" },
                { "bufferView": inverse, "componentType": 5126, "count": bones, "type": "MAT4" }
            ],
            "materials": [{ "doubleSided": true }],
            "scene": 0
        });
        if self.skin {
            mesh["attributes"]["JOINTS_0"] = json!(2);
            mesh["attributes"]["WEIGHTS_0"] = json!(3);
            nodes[0]["skin"] = json!(0);
            let more: Vec<usize> = (4..4 + self.more).collect();
            let children: Vec<usize> = std::iter::once(3).chain(more.iter().copied()).collect();
            nodes.push(json!({ "name": "rig", "children": [2], "translation": self.root }));
            nodes.push(json!({ "name": "lower", "children": children }));
            nodes.push(
                json!({ "name": "upper", "translation": [0.0, ELBOW, 0.0], "scale": self.squash }),
            );
            nodes.extend(more.iter().map(|i| json!({ "name": format!("more{i}") })));
            let joints: Vec<usize> = [3, 2].into_iter().chain(more).collect();
            root["skins"] = json!([{ "inverseBindMatrices": 4, "joints": joints }]);
        }
        let top: Vec<usize> = if self.skin { vec![0, 1] } else { vec![0] };
        root["meshes"] = json!([{ "primitives": [mesh] }]);
        root["nodes"] = json!(nodes);
        root["scenes"] = json!([{ "nodes": top }]);
        let mut text = serde_json::to_vec(&root).unwrap();
        text.resize(text.len().next_multiple_of(4), b' ');
        let mut out = Vec::new();
        let total = 28 + text.len() + bin.len();
        let words: [u32; 5] = [0x4654_6C67, 2, total as u32, text.len() as u32, 0x4E4F_534A];
        out.extend(words.into_iter().flat_map(u32::to_le_bytes));
        out.extend(text);
        out.extend(
            [bin.len() as u32, 0x004E_4942]
                .into_iter()
                .flat_map(u32::to_le_bytes),
        );
        out.extend(bin);
        out
    }
}
