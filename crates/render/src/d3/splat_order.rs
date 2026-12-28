//! Which splats of a cloud a camera sees, and their order from far to near.

use assets3d::{SPLATS_IN_BLOCK, SplatCloudAsset3d};

/// Texels to a block: the block itself and its splats.
const TEXELS: u32 = SPLATS_IN_BLOCK as u32 + 1;
/// The keys that splats are sorted by, of which the farthest and the nearest few blocks have [`TAIL`] each.
const KEYS: usize = 1 << 16;
const TAIL: f32 = 2_048.0;
/// A splat is drawn out to this many standard deviations, where it has faded to e to the power of -4.
pub const REACH: f32 = 2.828_427;
/// The most a splat grows to cover for those that are left out.
const MOST_GROWTH: f32 = 2.0;

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(super) struct Block {
    pub(super) middle: [f32; 3],
    pub(super) half: [f32; 3],
    /// How far its splats reach past their middles.
    pub(super) reach: f32,
}

/// What sorting and culling need to know of a cloud, in its own space.
#[derive(Default)]
pub struct SplatPlaces {
    pub(super) places: Vec<[f32; 3]>,
    pub(super) blocks: Vec<Block>,
    /// How much the first splats of all the blocks cover, by how many of them.
    pub(super) cover: Vec<f64>,
    /// The second width of a splat in the middle of all, as a standard deviation.
    pub(super) typical: f32,
}

/// How one camera sees one cloud.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplatView {
    /// From the cloud's space to clip space.
    pub clip: [[f32; 4]; 4],
    /// How much nearer to the camera a splat is for each unit along the cloud's axes.
    pub nearer: [f32; 3],
}

impl SplatPlaces {
    pub fn new(cloud: &SplatCloudAsset3d) -> SplatPlaces {
        let mut places = Vec::with_capacity(cloud.splats.len());
        let mut cover = vec![0.0; SPLATS_IN_BLOCK + 1];
        let (mut widths, mut solid) = (0u64, 0u64);
        let each = cloud
            .blocks
            .iter()
            .zip(cloud.splats.chunks(SPLATS_IN_BLOCK));
        let blocks = each.map(|(block, splats)| {
            let (origin, step) = (block.origin.map(f32::from_bits), f32::from_bits(block.step));
            let (mut low, mut high, mut widest) = ([f32::MAX; 3], [f32::MIN; 3], 0);
            for (n, s) in splats.iter().enumerate() {
                let at = [0, 1, 2].map(|i| origin[i] + step * f32::from(s.place[i]));
                (low, high) = (
                    [0, 1, 2].map(|i| low[i].min(at[i])),
                    [0, 1, 2].map(|i| high[i].max(at[i])),
                );
                let mut size = s.size;
                size.sort_unstable();
                widest = widest.max(size[2]);
                let area = f64::from(u32::from(size[1]) + u32::from(size[2])) / 16.0 - 20.0;
                cover[n + 1] += area.exp() * f64::from(s.color[3]);
                places.push(at);
                if s.color[3] > 0 {
                    (widths, solid) = (widths + u64::from(size[1]), solid + 1);
                }
            }
            Block {
                middle: [0, 1, 2].map(|i| (low[i] + high[i]) * 0.5),
                half: [0, 1, 2].map(|i| (high[i] - low[i]) * 0.5),
                reach: (f32::from(widest) / 16.0 - 10.0).exp() * REACH,
            }
        });
        let blocks = blocks.collect();
        for n in 0..SPLATS_IN_BLOCK {
            cover[n + 1] += cover[n];
        }
        SplatPlaces {
            places,
            blocks,
            cover,
            typical: (widths as f32 / solid.max(1) as f32 / 16.0 - 10.0).exp(),
        }
    }

    pub fn len(&self) -> usize {
        self.places.len()
    }

    pub fn is_empty(&self) -> bool {
        self.places.is_empty()
    }

    /// How many splats of each block to draw so that there are at most about `limit`, and how much larger to draw them.
    /// A block starts with its largest and most solid splats.
    pub fn thin(&self, limit: usize) -> (usize, f32) {
        if self.len() <= limit {
            return (SPLATS_IN_BLOCK, 1.0);
        }
        let keep = (SPLATS_IN_BLOCK * limit / self.len()).max(1);
        let grow = (self.cover[SPLATS_IN_BLOCK] / self.cover[keep].max(f64::MIN_POSITIVE)).sqrt();
        (keep, (grow as f32).min(MOST_GROWTH))
    }

    /// The first `keep` splats of a block, as places in the texture.
    fn block(&self, block: u32, keep: usize) -> (u32, &[[f32; 3]]) {
        let start = block as usize * SPLATS_IN_BLOCK;
        let end = (start + keep).min(self.len());
        (block * TEXELS + 1, &self.places[start..end])
    }

    /// The first `keep` splats of every block, in no order.
    pub fn every(&self, keep: usize) -> Vec<u32> {
        let ids = |b| {
            let (first, places) = self.block(b, keep);
            first..first + places.len() as u32
        };
        (0..self.blocks.len() as u32).flat_map(ids).collect()
    }

    fn place(&self, id: u32) -> [f32; 3] {
        self.places[(id / TEXELS) as usize * SPLATS_IN_BLOCK + (id % TEXELS) as usize - 1]
    }

    /// Puts the blocks that may be in the picture into `out`.
    fn seen(&self, view: &SplatView, grow: f32, out: &mut Vec<u32>) {
        let row = |r: usize| [0, 1, 2, 3].map(|c| view.clip[c][r]);
        let [x, y, z, w] = [0, 1, 2, 3].map(row);
        // The sides are a little outside the picture, for the blur of a third of a pixel.
        let side = |v: [f32; 4], sign: f32| [0, 1, 2, 3].map(|i| w[i] * 1.02 + sign * v[i]);
        let far = [0, 1, 2, 3].map(|i| w[i] - z[i]);
        let planes = [
            side(x, 1.0),
            side(x, -1.0),
            side(y, 1.0),
            side(y, -1.0),
            z,
            far,
        ];
        let planes = planes.map(|[a, b, c, d]| {
            (
                [a, b, c],
                [a, b, c].map(f32::abs),
                d,
                dot([a, b, c], [a, b, c]).sqrt(),
            )
        });
        let inside = |b: &Block| {
            let side = |(n, wide, d, length): &([f32; 3], [f32; 3], f32, f32)| {
                dot(*n, b.middle) + dot(*wide, b.half) + length * b.reach * grow + d >= 0.0
            };
            planes.iter().all(side)
        };
        out.clear();
        out.extend(
            (0..)
                .zip(&self.blocks)
                .filter(|(_, b)| inside(b))
                .map(|(i, _)| i),
        );
    }

    /// From a depth to its key: most keys go to where most blocks are, so that a few far away cost no precision.
    fn keys(&self, nearer: [f32; 3], seen: &[u32]) -> impl Fn(f32) -> usize + use<> {
        let wide = nearer.map(f32::abs);
        let ends = |sign: f32| -> Vec<f32> {
            let end = |&b: &u32| {
                let b = &self.blocks[b as usize];
                dot(nearer, b.middle) + sign * dot(wide, b.half)
            };
            seen.iter().map(end).collect()
        };
        let (mut low, mut high) = (ends(-1.0), ends(1.0));
        let most = |a: &f32, b: &f32| a.total_cmp(b);
        let some = seen.len() / 50;
        let farthest = low.iter().copied().fold(f32::MAX, f32::min);
        let nearest = high.iter().copied().fold(f32::MIN, f32::max);
        let far = *low.select_nth_unstable_by(some, most).1;
        let near = *high.select_nth_unstable_by(seen.len() - 1 - some, most).1;
        let near = near.max(far);
        let scale = |keys: f32, width: f32| keys / width.max(f32::MIN_POSITIVE);
        let bulk = KEYS as f32 - 2.0 * TAIL;
        let [first, middle, last] = [
            scale(TAIL, far - farthest),
            scale(bulk, near - far),
            scale(TAIL, nearest - near),
        ];
        move |depth| {
            let key = if depth < far {
                (depth - farthest) * first
            } else if depth <= near {
                TAIL + (depth - far) * middle
            } else {
                TAIL + bulk + (depth - near) * last
            };
            (key as usize).min(KEYS - 1)
        }
    }
}

/// The splats that one camera draws of one cloud, from far to near.
#[derive(Default)]
pub struct SplatOrder {
    nearer: [f32; 3],
    pub(super) keep: usize,
    seen: Vec<u32>,
    /// Places in the texture.
    pub ids: Vec<u32>,
}

/// Memory for sorting, kept between frames.
#[derive(Default)]
pub struct SplatScratch {
    seen: Vec<u32>,
    keys: Vec<u16>,
    starts: Vec<u32>,
}

impl SplatOrder {
    /// Sorts again if the camera turned, or other blocks came into the picture, and says whether it did.
    pub fn update(
        &mut self,
        cloud: &SplatPlaces,
        view: &SplatView,
        (keep, grow): (usize, f32),
        scratch: &mut SplatScratch,
    ) -> bool {
        let SplatScratch { seen, keys, starts } = scratch;
        cloud.seen(view, grow, seen);
        if self.nearer == view.nearer && self.keep == keep && self.seen == *seen {
            return false;
        }
        (self.nearer, self.keep) = (view.nearer, keep);
        std::mem::swap(&mut self.seen, seen);
        self.ids.clear();
        if self.seen.is_empty() {
            return true;
        }
        // Counting: how many splats have each key, then where the first of each key goes.
        let key = cloud.keys(view.nearer, &self.seen);
        keys.clear();
        starts.clear();
        starts.resize(KEYS, 0);
        for &b in &self.seen {
            for &at in cloud.block(b, keep).1 {
                let key = key(dot(view.nearer, at));
                starts[key] += 1;
                keys.push(key as u16);
            }
        }
        let mut sum = 0;
        for start in starts.iter_mut() {
            sum += std::mem::replace(start, sum);
        }
        self.ids.resize(keys.len(), 0);
        let mut keys = keys.iter();
        for &b in &self.seen {
            let (first, places) = cloud.block(b, keep);
            for (id, key) in (first..first + places.len() as u32).zip(&mut keys) {
                let to = &mut starts[usize::from(*key)];
                self.ids[*to as usize] = id;
                *to += 1;
            }
        }
        true
    }

    /// The depths of the farthest and the nearest splat, along [`SplatView::nearer`].
    pub fn ends(&self, cloud: &SplatPlaces) -> Option<[f32; 2]> {
        let depth = |id: &u32| dot(self.nearer, cloud.place(*id));
        Some([depth(self.ids.first()?), depth(self.ids.last()?)])
    }

    /// How many splats are farther than `depth`.
    pub fn farther(&self, cloud: &SplatPlaces, depth: f32) -> usize {
        self.ids
            .partition_point(|&id| dot(self.nearer, cloud.place(id)) < depth)
    }
}
