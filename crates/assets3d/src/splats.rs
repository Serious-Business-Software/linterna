//! The packed form of a cloud of Gaussian splats: the chunk `SPLT` of an `L3D2` container.
//!
//! A splat takes 16 bytes, and the four words of [`Splat3d::words`] are what the shaders read. Splats are stored in
//! blocks of [`SPLATS_IN_BLOCK`] that lie close together, so that 15 bits for each axis of a place are enough. Like the
//! rest of the crate this handles single-precision numbers as their IEEE 754 bits.

use crate::l3d::Enc;
use crate::l3d_dec::Dec;
use crate::{
    Asset3dError, ChunkCodec, L3d2ChunkSpec, L3d2Header, L3dView, ensure, write_l3d2_container,
};
use sha2::{Digest, Sha256};

/// The most splats in one cloud.
pub const MAX_SPLATS: usize = 1 << 20;
/// The splats of a block, which with the block itself make 256 texels.
pub const SPLATS_IN_BLOCK: usize = 255;
/// The highest value of one axis of [`Splat3d::place`].
pub const MAX_SPLAT_PLACE: u16 = 0x7FFF;

const TAG: [u8; 4] = *b"SPLT";
const VERSION: u32 = 1;
const BYTES: usize = 16;
/// The bits of 2^24 and of 2^10: how far a block may be from the middle, and how coarse.
pub(crate) const FARTHEST: u32 = 0x4B80_0000;
const COARSEST: u32 = 0x4480_0000;

/// One splat: an ellipsoid of colour that fades from its middle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Splat3d {
    /// Its middle, in steps from the origin of its block, at most [`MAX_SPLAT_PLACE`].
    pub place: [u16; 3],
    /// Which of the turn's `x`, `y`, `z` and `w` is left out: the largest one, which is positive.
    pub left_out: u8,
    /// The other three in order: 128 is 0, and 1 and 255 are the square root of one half, down and up.
    pub turn: [u8; 3],
    /// The standard deviation along each axis is `exp(size / 16 - 10)`.
    pub size: [u8; 3],
    /// Red, green and blue in sRGB, and the opacity in the middle.
    pub color: [u8; 4],
}

impl Splat3d {
    fn bytes(&self) -> [u8; BYTES] {
        let [x, y, z] = self.place.map(|v| (v & MAX_SPLAT_PLACE).to_le_bytes());
        let ([a, b, c], [i, j, k], [red, green, blue, alpha]) = (self.turn, self.size, self.color);
        let (low, high) = ((self.left_out & 1) << 7, (self.left_out & 2) << 6);
        [
            x[0],
            x[1] | low,
            y[0],
            y[1] | high,
            z[0],
            z[1],
            a,
            b,
            c,
            i,
            j,
            k,
            red,
            green,
            blue,
            alpha,
        ]
    }

    /// The splat as the shaders read it.
    pub fn words(&self) -> [u32; 4] {
        let b = self.bytes();
        [0, 4, 8, 12].map(|i| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]))
    }

    fn from_bytes(b: [u8; BYTES]) -> Result<Splat3d, Asset3dError> {
        ensure(b[5] < 128, "splat place")?;
        let axis = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]) & MAX_SPLAT_PLACE;
        Ok(Splat3d {
            place: [axis(0), axis(2), axis(4)],
            left_out: b[1] >> 7 | (b[3] >> 7) << 1,
            turn: [b[6], b[7], b[8]],
            size: [b[9], b[10], b[11]],
            color: [b[12], b[13], b[14], b[15]],
        })
    }
}

/// Where the places of a block's splats are: `origin + step * place`, both as the bits of an `f32`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SplatBlock3d {
    pub origin: [u32; 3],
    pub step: u32,
}

/// A cloud of splats. Block `n` holds the splats from `n * SPLATS_IN_BLOCK` on, those that cover most first: with little
/// time to draw, the others are left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SplatCloudAsset3d {
    pub blocks: Vec<SplatBlock3d>,
    pub splats: Vec<Splat3d>,
}

impl SplatCloudAsset3d {
    fn check(&self) -> Result<(), Asset3dError> {
        let count = self.splats.len();
        ensure((1..=MAX_SPLATS).contains(&count), "splat count")?;
        ensure(
            self.blocks.len() == count.div_ceil(SPLATS_IN_BLOCK),
            "splat blocks",
        )?;
        let near = |v: &u32| v & 0x7FFF_FFFF <= FARTHEST;
        let sound = |b: &SplatBlock3d| b.origin.iter().all(near) && b.step <= COARSEST;
        ensure(self.blocks.iter().all(sound), "splat block")?;
        let sound = |s: &Splat3d| s.left_out < 4 && s.place.iter().all(|&v| v <= MAX_SPLAT_PLACE);
        ensure(self.splats.iter().all(sound), "splat place")
    }

    /// Packs the cloud into a file.
    pub fn encode(&self) -> Result<Vec<u8>, Asset3dError> {
        self.write(&[])
    }

    /// The same with more chunks after the splats.
    pub(crate) fn write(&self, more: &[L3d2ChunkSpec<'_>]) -> Result<Vec<u8>, Asset3dError> {
        self.check()?;
        let mut raw = Enc(Vec::new());
        for word in [VERSION, self.splats.len() as u32, 0, 0] {
            raw.u32(word);
        }
        for b in &self.blocks {
            b.origin.iter().chain([&b.step]).for_each(|&w| raw.u32(w));
        }
        // All first bytes, then all second ones: like bytes together deflate better.
        let all: Vec<_> = self.splats.iter().map(Splat3d::bytes).collect();
        for plane in 0..BYTES {
            raw.0.extend(all.iter().map(|b| b[plane]));
        }
        let mut print = Sha256::new_with_prefix(&raw.0);
        more.iter().for_each(|c| print.update(c.raw));
        let header = L3d2Header {
            render_fingerprint: print.finalize().into(),
            ..L3d2Header::default()
        };
        let chunk = L3d2ChunkSpec {
            tag: TAG,
            codec: ChunkCodec::Deflate,
            align_log2: 0,
            flags: 0,
            raw: &raw.0,
        };
        write_l3d2_container(&header, &[&[chunk], more].concat())
    }

    /// Reads a file that [`Self::encode`] wrote. Any other bytes are an error.
    pub fn decode(bytes: &[u8]) -> Result<SplatCloudAsset3d, Asset3dError> {
        let view = L3dView::parse(bytes)?;
        let missing = Asset3dError::InvalidL3d("not a splat cloud");
        let entry = view.chunk_entry(TAG).ok_or(missing)?;
        // Before anything is inflated.
        let most = BYTES * (1 + MAX_SPLATS.div_ceil(SPLATS_IN_BLOCK) + MAX_SPLATS);
        ensure(entry.raw_len as usize <= most, "splat count")?;
        let raw = view.chunk_bytes(TAG)?;
        let mut d = Dec(&raw);
        ensure(d.u32()? == VERSION, "splat version")?;
        let count = d.u32()? as usize;
        ensure(d.u64()? == 0, "reserved")?;
        ensure((1..=MAX_SPLATS).contains(&count), "splat count")?;
        // The count is now small enough that nothing below can overflow.
        let blocks = count.div_ceil(SPLATS_IN_BLOCK);
        ensure(raw.len() == BYTES * (1 + blocks + count), "splat length")?;
        let block = |_| {
            Ok(SplatBlock3d {
                origin: [d.u32()?, d.u32()?, d.u32()?],
                step: d.u32()?,
            })
        };
        let blocks = (0..blocks)
            .map(block)
            .collect::<Result<_, Asset3dError>>()?;
        let planes = d.0;
        let splat = |i| Splat3d::from_bytes(std::array::from_fn(|p| planes[p * count + i]));
        let splats = (0..count).map(splat).collect::<Result<_, _>>()?;
        let cloud = SplatCloudAsset3d { blocks, splats };
        cloud.check()?;
        Ok(cloud)
    }

    /// The cloud as the shaders read it: for each block the block and then its splats, padded to 256 texels of four
    /// words.
    pub fn texels(&self) -> Vec<[u32; 4]> {
        let mut out = Vec::with_capacity(self.blocks.len() * (SPLATS_IN_BLOCK + 1));
        for (block, splats) in self.blocks.iter().zip(self.splats.chunks(SPLATS_IN_BLOCK)) {
            let [x, y, z] = block.origin;
            out.push([x, y, z, block.step]);
            out.extend(splats.iter().map(Splat3d::words));
            out.resize(out.len().next_multiple_of(SPLATS_IN_BLOCK + 1), [0; 4]);
        }
        out
    }
}
