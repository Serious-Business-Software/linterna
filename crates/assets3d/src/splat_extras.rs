//! What a cloud of Gaussian splats can have besides its splats: the way each one faces, for the light of a game (chunk
//! `SPLF`), how it shines in that light (chunk `SPLG`), and the bones that move it (chunk `SPLB`). A pack has any of them
//! or none, and a reader that does not know them passes over them.

use crate::l3d::Enc;
use crate::l3d_dec::Dec;
use crate::splats::{FARTHEST, MAX_SPLATS, SplatCloudAsset3d};
use crate::{Asset3dError, ChunkCodec, L3d2ChunkSpec, L3dView, ensure};
use std::borrow::Cow;

/// The most bones that can move a cloud.
pub const MAX_SPLAT_JOINTS: usize = 256;
/// The weights of a splat's four bones add up to this.
pub const SPLAT_WEIGHT: u16 = 1023;

const VERSION: u32 = 1;
const FACINGS: [u8; 4] = *b"SPLF";
const BONES: [u8; 4] = *b"SPLB";
const SHINES: [u8; 4] = *b"SPLG";
/// Bytes of a header, a matrix, and a splat's part in either chunk.
const HEADER: usize = 16;
const MATRIX: usize = 48;
const FACING: usize = 3;
const SHINE: usize = 2;
const BONE: usize = 8;

/// The way a splat faces, without which of its two sides is the outside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SplatFacing3d {
    /// The direction folded onto an octahedron seen from +z: 128 is 0, 1 and 255 are -1 and 1.
    pub around: [u8; 2],
    /// From 0 for a splat that faces no way, being round, to 255.
    pub sure: u8,
}

impl SplatFacing3d {
    /// As the shaders read it.
    pub fn word(&self) -> u32 {
        u32::from_le_bytes([self.around[0], self.around[1], self.sure, 0])
    }
}

/// What the surface of a splat is like, for the light that it throws back: 0 to 255 for 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplatShine3d {
    /// 0 for a mirror and 255 for matt.
    pub rough: u8,
    pub metal: u8,
}

impl SplatShine3d {
    /// As the shaders read it: never 0, which is a splat without any.
    pub fn word(&self) -> u32 {
        u32::from_le_bytes([self.rough, self.metal, 1, 0])
    }

    /// Reads how each of a cloud's `count` splats shines: nothing when the pack does not say.
    pub fn decode(bytes: &[u8], count: usize) -> Result<Vec<SplatShine3d>, Asset3dError> {
        let view = L3dView::parse(bytes)?;
        let Some(raw) = chunk(&view, SHINES, HEADER, SHINE)? else {
            return Ok(Vec::new());
        };
        let mut d = Dec(&raw);
        ensure(d.u32()? == VERSION, "splat shines version")?;
        ensure(d.u32()? as usize == count, "splat shines count")?;
        ensure(d.u64()? == 0, "reserved")?;
        let length = HEADER + SHINE * count;
        ensure(raw.len() == length, "splat shines length")?;
        let shine = |i| {
            let [rough, metal] = splat(d.0, count, i);
            SplatShine3d { rough, metal }
        };
        Ok((0..count).map(shine).collect())
    }
}

/// The bones that move a splat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SplatBones3d {
    pub joints: [u8; 4],
    /// The weights of the last three joints, together at most [`SPLAT_WEIGHT`]. The first has the rest.
    pub weights: [u16; 3],
}

impl SplatBones3d {
    /// As the shaders read it: the joints, and the weights in 10 bits each.
    pub fn words(&self) -> [u32; 2] {
        let [b, c, d] = self.weights.map(u32::from);
        [u32::from_le_bytes(self.joints), b | c << 10 | d << 20]
    }

    fn bytes(&self) -> [u8; BONE] {
        let [joints, weights] = self.words().map(u32::to_le_bytes);
        std::array::from_fn(|i| if i < 4 { joints[i] } else { weights[i - 4] })
    }

    fn from_bytes([a, b, c, d, rest @ ..]: [u8; BONE]) -> Result<SplatBones3d, Asset3dError> {
        let word = u32::from_le_bytes(rest);
        ensure(word >> 30 == 0, "splat bones weight")?;
        Ok(SplatBones3d {
            joints: [a, b, c, d],
            weights: [0, 10, 20].map(|by| (word >> by & 0x3FF) as u16),
        })
    }
}

/// What a skeleton needs to move a cloud.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SplatSkin3d {
    /// For each joint of the skeleton the way back from its place at rest: three rows of a matrix, as the bits of an
    /// `f32`. A cloud lies as its model does at rest, so a pose is applied after this.
    pub from_rest: Vec<[[u32; 4]; 3]>,
    /// The bones of every splat, in the order of the cloud's splats.
    pub splats: Vec<SplatBones3d>,
}

/// Everything a cloud can have besides its splats.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SplatExtras3d {
    /// Empty, or one for every splat of the cloud, in their order.
    pub facings: Vec<SplatFacing3d>,
    /// Empty, or one for every splat of the cloud, in their order.
    pub shines: Vec<SplatShine3d>,
    pub skin: Option<SplatSkin3d>,
}

/// The raw bytes of a chunk for `count` splats of `each` bytes after `most` other ones, checked before it is inflated.
fn chunk<'a>(
    view: &L3dView<'a>,
    tag: [u8; 4],
    most: usize,
    each: usize,
) -> Result<Option<Cow<'a, [u8]>>, Asset3dError> {
    let Some(entry) = view.chunk_entry(tag) else {
        return Ok(None);
    };
    let fits = entry.raw_len as usize <= most + each * MAX_SPLATS;
    ensure(fits, "splat extras length")?;
    view.chunk_bytes(tag).map(Some)
}

/// All first bytes, then all second ones: like bytes together deflate better.
fn planes<const N: usize>(out: &mut Enc, all: impl Iterator<Item = [u8; N]> + Clone) {
    for plane in 0..N {
        out.0.extend(all.clone().map(|b| b[plane]));
    }
}

fn splat<const N: usize>(planes: &[u8], count: usize, i: usize) -> [u8; N] {
    std::array::from_fn(|p| planes[p * count + i])
}

fn header(count: usize, joints: usize) -> Enc {
    let mut raw = Enc(Vec::new());
    for word in [VERSION, count as u32, joints as u32, 0] {
        raw.u32(word);
    }
    raw
}

impl SplatSkin3d {
    fn check(&self, count: usize) -> Result<(), Asset3dError> {
        let joints = self.from_rest.len();
        let some = (1..=MAX_SPLAT_JOINTS).contains(&joints);
        ensure(some, "splat bones joint count")?;
        ensure(self.splats.len() == count, "splat bones count")?;
        let near = |v: &u32| v & 0x7FFF_FFFF <= FARTHEST;
        let sound = self.from_rest.iter().flatten().flatten().all(near);
        ensure(sound, "splat bones matrix")?;
        let mut bones = self.splats.iter();
        let there = bones.all(|b| b.joints.iter().all(|&j| usize::from(j) < joints));
        ensure(there, "splat bones joint")?;
        let sum = |b: &SplatBones3d| b.weights.iter().map(|&w| u32::from(w)).sum::<u32>();
        let whole = |b| sum(b) <= u32::from(SPLAT_WEIGHT);
        ensure(self.splats.iter().all(whole), "splat bones weight")
    }

    /// Reads the bones of a cloud of `count` splats, or none when the pack has none.
    pub fn decode(bytes: &[u8], count: usize) -> Result<Option<SplatSkin3d>, Asset3dError> {
        let view = L3dView::parse(bytes)?;
        let most = HEADER + MATRIX * MAX_SPLAT_JOINTS;
        let Some(raw) = chunk(&view, BONES, most, BONE)? else {
            return Ok(None);
        };
        let mut d = Dec(&raw);
        ensure(d.u32()? == VERSION, "splat bones version")?;
        ensure(d.u32()? as usize == count, "splat bones count")?;
        let joints = d.u32()? as usize;
        let some = (1..=MAX_SPLAT_JOINTS).contains(&joints);
        ensure(some, "splat bones joint count")?;
        ensure(d.u32()? == 0, "reserved")?;
        let length = HEADER + MATRIX * joints + BONE * count;
        ensure(raw.len() == length, "splat bones length")?;
        let mut from_rest = vec![[[0; 4]; 3]; joints];
        for value in from_rest.iter_mut().flatten().flatten() {
            *value = d.u32()?;
        }
        let bones = (0..count).map(|i| SplatBones3d::from_bytes(splat(d.0, count, i)));
        let splats = bones.collect::<Result<_, _>>()?;
        let skin = SplatSkin3d { from_rest, splats };
        skin.check(count)?;
        Ok(Some(skin))
    }

    fn raw(&self) -> Vec<u8> {
        let mut raw = header(self.splats.len(), self.from_rest.len());
        let values = self.from_rest.iter().flatten().flatten();
        values.for_each(|&v| raw.u32(v));
        planes(&mut raw, self.splats.iter().map(SplatBones3d::bytes));
        raw.0
    }
}

impl SplatFacing3d {
    /// Reads the way each of a cloud's `count` splats faces: nothing when the pack does not say.
    pub fn decode(bytes: &[u8], count: usize) -> Result<Vec<SplatFacing3d>, Asset3dError> {
        let view = L3dView::parse(bytes)?;
        let Some(raw) = chunk(&view, FACINGS, HEADER, FACING)? else {
            return Ok(Vec::new());
        };
        let mut d = Dec(&raw);
        ensure(d.u32()? == VERSION, "splat facings version")?;
        ensure(d.u32()? as usize == count, "splat facings count")?;
        ensure(d.u64()? == 0, "reserved")?;
        let length = HEADER + FACING * count;
        ensure(raw.len() == length, "splat facings length")?;
        let facing = |i| {
            let [x, y, sure] = splat(d.0, count, i);
            let around = [x, y];
            SplatFacing3d { around, sure }
        };
        Ok((0..count).map(facing).collect())
    }
}

impl SplatCloudAsset3d {
    /// Packs the cloud and what else it has into a file. Without extras the bytes are those of [`Self::encode`].
    pub fn encode_with(&self, extras: &SplatExtras3d) -> Result<Vec<u8>, Asset3dError> {
        let count = self.splats.len();
        let mut parts = Vec::new();
        if !extras.facings.is_empty() {
            let one_each = extras.facings.len() == count;
            ensure(one_each, "splat facings count")?;
            let mut raw = header(count, 0);
            let bytes = |f: &SplatFacing3d| [f.around[0], f.around[1], f.sure];
            planes(&mut raw, extras.facings.iter().map(bytes));
            parts.push((FACINGS, raw.0));
        }
        if !extras.shines.is_empty() {
            ensure(extras.shines.len() == count, "splat shines count")?;
            let mut raw = header(count, 0);
            planes(&mut raw, extras.shines.iter().map(|s| [s.rough, s.metal]));
            parts.push((SHINES, raw.0));
        }
        if let Some(skin) = &extras.skin {
            skin.check(count)?;
            parts.push((BONES, skin.raw()));
        }
        let chunk = |(tag, raw)| L3d2ChunkSpec {
            tag,
            codec: ChunkCodec::Deflate,
            align_log2: 0,
            flags: 0,
            raw,
        };
        let more = parts.iter().map(|(tag, raw)| chunk((*tag, &raw[..])));
        self.write(&more.collect::<Vec<_>>())
    }
}
