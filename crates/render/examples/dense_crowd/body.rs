//! A dense body made by code, so that the measurement runs without an asset.

use assets3d::{
    AuthoredForward, JointAsset3d, L3dVertexWords, ModelAsset3d, ModelSimData, SkinBindAsset3d,
    SubmeshAsset3d,
};
use fixed::{Aabb3, Affine3, Fx, QuatFx, Vec3Fx};

pub fn fx(v: f32) -> Fx {
    Fx((v * 65536.0) as i32)
}

pub fn vec3([x, y, z]: [f32; 3]) -> Vec3Fx {
    Vec3Fx::new(fx(x), fx(y), fx(z))
}

pub fn corner(pos: [f32; 3], normal: [f32; 3], color: [u8; 3]) -> L3dVertexWords {
    let long = normal.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
    L3dVertexWords {
        pos: pos.map(f32::to_bits),
        normal: normal.map(|v| (v / long).to_bits()),
        uv0: [0; 2],
        tangent: [1.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
        color_rgba8: u32::from_le_bytes([color[0], color[1], color[2], 255]),
        uv1: [0; 2],
        joints_u8x4: 0,
        weights_unorm16x4: [65_535, 0],
    }
}

pub fn model(mesh: (Vec<L3dVertexWords>, Vec<u32>), joints: Vec<JointAsset3d>) -> ModelAsset3d {
    let bones = joints.len() as u16;
    let skins = (bones > 0).then(|| SkinBindAsset3d {
        name: "body".into(),
        joints,
        root_transform: Affine3::IDENTITY,
    });
    ModelAsset3d {
        fingerprint: [1; 32],
        sim: ModelSimData {
            authored_forward: AuthoredForward::NegZ,
            bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::splat(Fx::from_int(200))),
            sockets: Vec::new(),
            equipment_sets: Vec::new(),
            submesh_groups: vec![0],
            colliders: Vec::new(),
        },
        submeshes: vec![SubmeshAsset3d {
            name: "mesh".into(),
            part_order: None,
            group: 0,
            material: None,
            skin: (bones > 0).then_some(0),
            bone_palette: (0..bones).collect(),
            vertices: mesh.0,
            indices: mesh.1,
            morph_targets: Vec::new(),
            default_morph_weights: Vec::new(),
        }],
        materials: Vec::new(),
        textures: Vec::new(),
        skins: skins.into_iter().collect(),
        clips: Vec::new(),
    }
}

/// The joints of the body made here: the name, the one it hangs on, and where it is.
const JOINTS: [(&str, Option<u16>, [f32; 3]); 11] = [
    ("base", None, [0.0, 1.0, 0.0]),
    ("ribs", Some(0), [0.0, 1.25, 0.0]),
    ("skull", Some(1), [0.0, 1.65, 0.0]),
    ("upper_l", Some(1), [-0.27, 1.5, 0.0]),
    ("lower_l", Some(3), [-0.33, 1.2, 0.0]),
    ("upper_r", Some(1), [0.27, 1.5, 0.0]),
    ("lower_r", Some(5), [0.33, 1.2, 0.0]),
    ("thigh_l", Some(0), [-0.13, 0.95, 0.0]),
    ("shin_l", Some(7), [-0.15, 0.5, 0.0]),
    ("thigh_r", Some(0), [0.13, 0.95, 0.0]),
    ("shin_r", Some(9), [0.15, 0.5, 0.0]),
];

/// The limbs: two joints, where they start, bend and end, how thick they are, and a color.
type Limb = ([u8; 2], [[f32; 3]; 3], f32, [u8; 3]);
const LIMBS: [Limb; 6] = [
    (
        [0, 1],
        [[0.0, 0.85, 0.0], [0.0, 1.2, 0.0], [0.0, 1.6, 0.0]],
        0.24,
        [30, 70, 160],
    ),
    (
        [2, 2],
        [[0.0, 1.55, 0.0], [0.0, 1.78, 0.0], [0.0, 2.0, 0.0]],
        0.14,
        [210, 210, 215],
    ),
    (
        [3, 4],
        [[-0.25, 1.55, 0.0], [-0.33, 1.2, 0.0], [-0.38, 0.85, 0.0]],
        0.11,
        [170, 115, 85],
    ),
    (
        [5, 6],
        [[0.25, 1.55, 0.0], [0.33, 1.2, 0.0], [0.38, 0.85, 0.0]],
        0.11,
        [170, 115, 85],
    ),
    (
        [7, 8],
        [[-0.12, 1.0, 0.0], [-0.15, 0.5, 0.0], [-0.16, 0.0, 0.0]],
        0.13,
        [220, 220, 225],
    ),
    (
        [9, 10],
        [[0.12, 1.0, 0.0], [0.15, 0.5, 0.0], [0.16, 0.0, 0.0]],
        0.13,
        [220, 220, 225],
    ),
];

/// A muscular body of about this many triangles, in one part with one skin, as generators make them.
pub fn body(triangles: usize) -> ModelAsset3d {
    let around = ((triangles as f32 / LIMBS.len() as f32 / 4.0).sqrt()) as u32;
    let along = around * 2;
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for (joints, [from, bend, to], thick, color) in LIMBS {
        let first = vertices.len() as u32;
        let place = |i: u32, k: u32| {
            let (t, angle) = (
                i as f32 / along as f32,
                k as f32 / around as f32 * std::f32::consts::TAU,
            );
            let (a, b, s) = match t < 0.5 {
                true => (from, bend, t * 2.0),
                false => (bend, to, t * 2.0 - 1.0),
            };
            let (sin, cos) = angle.sin_cos();
            let round = (1.0 - (2.0 * t - 1.0).powi(4)).max(0.0).sqrt();
            let muscle = 1.0 + 0.16 * (t * 12.0).sin() * (angle * 2.0).cos();
            let fiber = 1.0 + 0.012 * (angle * 23.0 + t * 9.0).sin() * (t * 41.0).cos();
            let r = thick * round * muscle * fiber;
            let middle = [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * s);
            [middle[0] + r * cos, middle[1], middle[2] + r * sin]
        };
        for i in 0..=along {
            for k in 0..around {
                let p = place(i, k);
                let step = |q: [f32; 3], r: [f32; 3]| [0, 1, 2].map(|c| q[c] - r[c]);
                let up = step(place((i + 1).min(along), k), place(i.max(1) - 1, k));
                let side = step(place(i, k + 1), place(i, k + around - 1));
                let n = [0, 1, 2].map(|c| {
                    let (x, y) = ((c + 1) % 3, (c + 2) % 3);
                    up[x] * side[y] - up[y] * side[x]
                });
                let pole = if (i == 0) == (bend[1] < from[1]) {
                    [0.0, 1.0, 0.0]
                } else {
                    [0.0, -1.0, 0.0]
                };
                let flat = n.iter().all(|v| v.abs() < 1e-12);
                let (sin, cos) = (k as f32 / around as f32 * std::f32::consts::TAU).sin_cos();
                let sign = (n[0] * cos + n[2] * sin).signum();
                let mut v = corner(p, if flat { pole } else { n.map(|v| v * sign) }, color);
                let t = ((i as f32 / along as f32 - 0.4) * 5.0).clamp(0.0, 1.0);
                let second = (t * 65_535.0) as u32;
                v.joints_u8x4 = u32::from_le_bytes([joints[0], joints[1], 0, 0]);
                v.weights_unorm16x4 = [(65_535 - second) | second << 16, 0];
                vertices.push(v);
            }
        }
        for i in 0..along {
            for k in 0..around {
                let [a, b] = [k, (k + 1) % around].map(|k| first + i * around + k);
                let [c, d] = [a + around, b + around];
                let square = match bend[1] < from[1] {
                    true => [a, b, c, b, d, c],
                    false => [a, c, b, b, c, d],
                };
                indices.extend(square);
            }
        }
    }
    let joints = JOINTS.iter().map(|&(name, parent, place)| {
        let from = parent.map_or([0.0; 3], |p| JOINTS[usize::from(p)].2);
        JointAsset3d {
            name: name.into(),
            parent,
            rest_pos: vec3([0, 1, 2].map(|k| place[k] - from[k])),
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::from_trs(vec3(place.map(|v| -v)), QuatFx::IDENTITY, Vec3Fx::ONE),
        }
    });
    model((vertices, indices), joints.collect())
}
