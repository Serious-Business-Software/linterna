//! How far a simpler surface can come away from the full one when its bones turn.
//!
//! Where two bones share vertices there is a joint, near the middle of those vertices. When one of the bones turns by an
//! angle there, a vertex moves by the angle times its distance from the joint and its share of the bone. A point on a
//! simpler triangle moves as the triangle's corners do, and the difference is what shows.

use crate::models3d_opt::OptimizedSubmesh;
use crate::models3d_qem::{SubmeshLodInputs, dot3};
use assets3d::VertexFormatId;
use std::collections::BTreeMap;

/// How far each joint is taken to turn from the pose that the part was made in, in radians.
const TURN: f64 = 1.0;
/// How much more a collapse avoids what bones pull apart than what moves the still surface. Found by trying on a runner of
/// 300,000 triangles: half of them were enough from 25 units with 0, from 3.7 with 1 and from 3.1 with 5, and no nearer
/// with more.
const CARE: f64 = 5.0;
/// The most bones of a vertex and of the three corners of a triangle.
const MOST: usize = 16;
/// The directions to the corners of a tetrahedron.
const WAYS: [[f64; 3]; 4] = [
    [1.0, 1.0, 1.0],
    [1.0, -1.0, -1.0],
    [-1.0, 1.0, -1.0],
    [-1.0, -1.0, 1.0],
];

/// The bones that a vertex follows, and how much.
type Skin = [(u8, f64); 4];

/// How much a vertex follows a bone.
fn follows(skin: &Skin, bone: u8) -> f64 {
    skin.iter().filter(|s| s.0 == bone).map(|s| s.1).sum()
}

/// What the vertices of a part are fixed to.
pub(crate) struct Bend {
    skin: Vec<Skin>,
    /// The joint between two bones, the one with the smaller number first. For a bone with itself, the middle of its joints.
    joints: BTreeMap<[u8; 2], [f64; 3]>,
}

impl Bend {
    /// `None` when the part follows no bones.
    pub fn new(opt: &OptimizedSubmesh, inputs: &SubmeshLodInputs) -> Option<Self> {
        let at = match opt.format {
            VertexFormatId::Skinned44 => 36,
            VertexFormatId::SkinnedUv1_52 => 44,
            VertexFormatId::Static32 | VertexFormatId::StaticUv1_40 => return None,
        };
        let vertices = opt.vertex_bytes.chunks_exact(opt.format.byte_stride());
        let skin = |(v, bones): (&[u8], &[u8; 4])| -> Skin {
            let share = |i: usize| u16::from_le_bytes([v[at + 2 * i], v[at + 2 * i + 1]]);
            std::array::from_fn(|i| (bones[i], f64::from(share(i)) / 65_535.0))
        };
        let skin: Vec<Skin> = vertices.zip(inputs.bone_ids.as_ref()?).map(skin).collect();
        let mut sums: BTreeMap<[u8; 2], (f64, [f64; 3])> = BTreeMap::new();
        for (all, p) in skin.iter().zip(&inputs.positions) {
            for (i, &(a, x)) in all.iter().enumerate() {
                for &(b, y) in all[..i].iter().filter(|o| o.0 != a && o.1 * x > 0.0) {
                    for pair in [[a.min(b), a.max(b)], [a, a], [b, b]] {
                        let (sum, middle) = sums.entry(pair).or_default();
                        *sum += x * y;
                        *middle = [0, 1, 2].map(|k| middle[k] + f64::from(p[k]) * x * y);
                    }
                }
            }
        }
        let middle = |(pair, (sum, at)): (_, (f64, [f64; 3]))| (pair, at.map(|v| v / sum));
        let joints = sums.into_iter().map(middle).collect();
        Some(Self { skin, joints })
    }

    /// Where two bones meet, or about there when they share no vertex.
    fn joint(&self, a: u8, b: u8) -> Option<&[f64; 3]> {
        let pairs = [[a.min(b), a.max(b)], [b, b], [a, a]];
        pairs.iter().find_map(|p| self.joints.get(p))
    }

    /// How far bones pull each vertex along four directions of their own, for a collapse to keep.
    pub fn pulls(&self, pos: &[[f64; 3]]) -> Vec<[f64; 4]> {
        let pull = |(skin, p): (&Skin, &[f64; 3])| {
            let mut out = [0.0; 4];
            for &(bone, share) in skin.iter().filter(|s| s.1 > 0.0) {
                let Some(joint) = self.joints.get(&[bone; 2]) else {
                    continue;
                };
                let arm = [0, 1, 2].map(|k| (p[k] - joint[k]) * share * CARE);
                for (i, sum) in out.iter_mut().enumerate() {
                    // Neighbouring bones have to pull in different directions for their shares to count.
                    let back = (usize::from(bone) / 4) & (1 << i) != 0;
                    let along = dot3(arm, WAYS[(i + usize::from(bone)) % 4]) * 0.5;
                    *sum += if back { -along } else { along };
                }
            }
            out
        };
        self.skin.iter().zip(pos).map(pull).collect()
    }

    /// How far the vertex `v` and the point of the triangle `t` that shows it, with these `shares` of its corners, can
    /// come apart.
    pub fn apart(&self, pos: &[[f64; 3]], v: usize, t: [u32; 3], shares: [f64; 3]) -> f64 {
        let own = &self.skin[v];
        // The other bones are judged against the one that holds the vertex most.
        let main = own
            .iter()
            .fold(own[0], |a, &b| if b.1 > a.1 { b } else { a })
            .0;
        let (mut bones, mut count) = ([0u8; MOST], 0);
        for &(bone, share) in own
            .iter()
            .chain(t.iter().flat_map(|&c| &self.skin[c as usize]))
        {
            if share > 0.0 && bone != main && !bones[..count].contains(&bone) {
                bones[count] = bone;
                count += 1;
            }
        }
        let moved = |&bone: &u8| {
            let joint = self.joint(main, bone).copied().unwrap_or_default();
            let pulled = |v: usize| {
                let much = follows(&self.skin[v], bone);
                [0, 1, 2].map(|k| (pos[v][k] - joint[k]) * much)
            };
            let mut off = pulled(v);
            for (c, share) in t.iter().zip(shares) {
                let corner = pulled(*c as usize);
                off = [0, 1, 2].map(|k| off[k] - corner[k] * share);
            }
            dot3(off, off).sqrt()
        };
        bones[..count].iter().map(moved).sum::<f64>() * TURN
    }
}
