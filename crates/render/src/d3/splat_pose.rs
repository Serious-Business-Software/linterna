//! Where the splats of a cloud are once bones have moved them, for sorting, culling and the shadow map. The shader moves
//! them once more by itself, as it does not get their places from here.

use super::splat_order::{Block, SplatOrder, SplatPlaces};
use assets3d::{SPLAT_WEIGHT, SPLATS_IN_BLOCK, SplatBones3d, SplatSkin3d};

/// A matrix as three rows, whose fourth is 0, 0, 0, 1.
pub type Rows = [[f32; 4]; 3];

const STILL: Rows = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

/// What moves each joint's splats from where they were captured, which is at rest. Joints without a pose stay there.
pub fn from_capture(skin: &SplatSkin3d, pose: &[Rows]) -> Vec<Rows> {
    let bone = |(joint, back): (usize, &[[u32; 4]; 3])| {
        let Some(now) = pose.get(joint) else {
            return STILL;
        };
        let back = back.map(|row| row.map(f32::from_bits));
        now.map(|row| {
            let mut out = [0, 1, 2, 3].map(|c| (0..3).map(|k| row[k] * back[k][c]).sum());
            out[3] += row[3];
            out
        })
    };
    skin.from_rest.iter().enumerate().map(bone).collect()
}

fn apply(rows: &Rows, [x, y, z]: [f32; 3]) -> [f32; 3] {
    rows.map(|r| r[0] * x + r[1] * y + r[2] * z + r[3])
}

fn moved(bones: &[Rows], of: &SplatBones3d, at: [f32; 3]) -> [f32; 3] {
    let bone = |i: usize| apply(&bones[usize::from(of.joints[i])], at);
    if of.weights == [0; 3] {
        return bone(0);
    }
    let rest = SPLAT_WEIGHT - of.weights.iter().sum::<u16>();
    let mut sum = [0.0; 3];
    for (i, weight) in [rest, of.weights[0], of.weights[1], of.weights[2]]
        .into_iter()
        .enumerate()
    {
        if weight > 0 {
            let (at, part) = (bone(i), f32::from(weight) / f32::from(SPLAT_WEIGHT));
            sum = [0, 1, 2].map(|k| sum[k] + at[k] * part);
        }
    }
    sum
}

/// No line gets longer than by this factor: the root of the largest sum in a row of the matrix times itself turned over,
/// which no eigenvalue exceeds. It holds for every mixture of bones too when it does for each.
fn stretch(m: &Rows) -> f32 {
    let column = |a: usize, b: usize| (0..3).map(|r| m[r][a] * m[r][b]).sum::<f32>().abs();
    let row = |a: usize| (0..3).map(|b| column(a, b)).sum::<f32>();
    row(0).max(row(1)).max(row(2)).sqrt()
}

impl SplatPlaces {
    /// Puts into `out` where the first `keep` splats of each block are, moved by `bones` from [`from_capture`]. It has no
    /// use for more of them.
    pub fn posed(&self, skin: &SplatSkin3d, bones: &[Rows], keep: usize, out: &mut SplatPlaces) {
        let longer: Vec<f32> = bones.iter().map(stretch).collect();
        out.cover.clone_from(&self.cover);
        out.places.resize(self.len(), [0.0; 3]);
        out.blocks.clear();
        let from = self.places.chunks(SPLATS_IN_BLOCK);
        let splats = from.zip(skin.splats.chunks(SPLATS_IN_BLOCK));
        let to = out.places.chunks_mut(SPLATS_IN_BLOCK);
        for (rest, ((from, joints), to)) in self.blocks.iter().zip(splats.zip(to)) {
            let (mut low, mut high, mut most) = ([f32::MAX; 3], [f32::MIN; 3], 0.0f32);
            for ((from, of), to) in from.iter().zip(joints).zip(to).take(keep) {
                let at = moved(bones, of, *from);
                low = [0, 1, 2].map(|i| low[i].min(at[i]));
                high = [0, 1, 2].map(|i| high[i].max(at[i]));
                let used = if of.weights == [0; 3] { 1 } else { 4 };
                for joint in &of.joints[..used] {
                    most = most.max(longer[usize::from(*joint)]);
                }
                *to = at;
            }
            out.blocks.push(Block {
                middle: [0, 1, 2].map(|i| (low[i] + high[i]) * 0.5),
                half: [0, 1, 2].map(|i| (high[i] - low[i]) * 0.5),
                reach: rest.reach * most,
            });
        }
    }

    /// A box around the blocks that are inside `within` in `rest`, which leaves out strays far from everything else.
    pub fn around(&self, rest: &SplatPlaces, within: [[f32; 3]; 2]) -> Option<[[f32; 3]; 2]> {
        let [low, high] = within;
        let inside = |b: &Block| {
            let slack = b.reach + 1e-3 * (high[0] - low[0]).abs();
            (0..3).all(|i| {
                b.middle[i] - b.half[i] >= low[i] - slack
                    && b.middle[i] + b.half[i] <= high[i] + slack
            })
        };
        let blocks = self.blocks.iter().zip(&rest.blocks);
        let near = blocks.filter(|(_, rest)| inside(rest)).map(|(b, _)| b);
        near.map(|b| {
            let wide = b.half.map(|h| h + b.reach);
            [
                [0, 1, 2].map(|i| b.middle[i] - wide[i]),
                [0, 1, 2].map(|i| b.middle[i] + wide[i]),
            ]
        })
        .reduce(|a, b| {
            [
                [0, 1, 2].map(|i| a[0][i].min(b[0][i])),
                [0, 1, 2].map(|i| a[1][i].max(b[1][i])),
            ]
        })
    }
}

impl SplatOrder {
    /// Sorts at the next update whatever the camera did, since the splats have moved.
    pub fn forget(&mut self) {
        // No order is of none in a block.
        self.keep = 0;
    }
}
