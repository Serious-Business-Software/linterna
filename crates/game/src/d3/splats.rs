//! Clouds of Gaussian splats: places and things captured from photographs. `cargo xtask assets` makes them from `.ply`
//! files; [`DrawItem3d::SplatCloud`](crate::d3::DrawItem3d::SplatCloud) draws them.

use core::hash::{Hash, Hasher};
use fixed::{Affine3, Fx, QuatFx, Vec3Fx, WorldPos3};

/// The middle and half the size of the upright box around a box that is drawn at this place, turn and scale.
pub(super) fn box_at(
    corners: [Vec3Fx; 2],
    pos: WorldPos3,
    rot: QuatFx,
    scale: Vec3Fx,
) -> (WorldPos3, Vec3Fx) {
    // Halved first, so that no box is too wide.
    let half = |v: Vec3Fx| Vec3Fx::new(Fx(v.x.0 / 2), Fx(v.y.0 / 2), Fx(v.z.0 / 2));
    let [low, high] = corners.map(half);
    let turned = Affine3::from_trs(Vec3Fx::ZERO, rot, scale);
    let middle = turned.apply_vector(low.add_sat(high));
    let [x, y, z] = turned.cols;
    let wide = high.sub_sat(low);
    let along = |v: Vec3Fx, by: Fx| {
        let size = |v: Fx| Fx(v.raw().saturating_abs());
        Vec3Fx::new(size(v.x), size(v.y), size(v.z)).scale_sat(size(by))
    };
    let half = along(x, wide.x).add_sat(along(y, wide.y));
    (pos.offset(middle), half.add_sat(along(z, wide.z)))
}

/// The splat clouds of a game, as `cargo xtask assets` writes them to `src/splats.rs`.
#[derive(Debug)]
pub struct SplatPack {
    pub blobs: &'static [&'static [u8]],
    /// For each cloud two opposite corners of the box around it, as the raw values of [`Fx`], without the few splats that
    /// lie far from the rest.
    pub bounds: &'static [[[i32; 3]; 2]],
}

/// One cloud of a pack.
#[derive(Clone, Copy)]
pub struct SplatCloud3dId {
    pub pack: &'static SplatPack,
    pub index: u16,
}

impl SplatCloud3dId {
    /// The middle and half the size of the upright box around the cloud when it is drawn at this place, turn and scale,
    /// or none when the pack has no such cloud.
    pub fn box_at(
        &self,
        pos: WorldPos3,
        rot: QuatFx,
        scale: Vec3Fx,
    ) -> Option<(WorldPos3, Vec3Fx)> {
        let corner = |[x, y, z]: [i32; 3]| Vec3Fx::new(Fx(x), Fx(y), Fx(z));
        let corners = self.pack.bounds.get(usize::from(self.index))?.map(corner);
        Some(box_at(corners, pos, rot, scale))
    }
}

/// How the lights of a scene fall on a cloud of splats. Its colours are taken for those of the surface, though the light that
/// the photographs were taken in is still part of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplatLight3d {
    /// How much of the photographs shows by itself, whatever the light: 0 for none, 1 for all, and more to glow.
    pub baked: Fx,
    /// How strong the light of the scene is on it: 1 as on other things.
    pub strength: Fx,
    /// Whether the lights and the sky shine in it, as in a polished thing.
    pub gloss: SplatGloss3d,
}

/// How a cloud of splats shines. Roughness and metal are from 0 to 1 and mean what they do in [`Material3d`](super::Material3d),
/// but a cloud is never quite a mirror: below a roughness of 0.3 it stays there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SplatGloss3d {
    /// As its pack says for each splat, and matt when it says nothing.
    #[default]
    Packed,
    /// Not at all, whatever the pack says.
    Matt,
    /// The same all over.
    Even { roughness: Fx, metallic: Fx },
}

impl Default for SplatLight3d {
    fn default() -> SplatLight3d {
        SplatLight3d {
            baked: Fx::ZERO,
            strength: Fx::ONE,
            gloss: SplatGloss3d::Packed,
        }
    }
}

impl PartialEq for SplatCloud3dId {
    fn eq(&self, other: &Self) -> bool {
        core::ptr::eq(self.pack, other.pack) && self.index == other.index
    }
}
impl Eq for SplatCloud3dId {}
impl Hash for SplatCloud3dId {
    fn hash<H: Hasher>(&self, state: &mut H) {
        core::ptr::hash(self.pack, state);
        self.index.hash(state);
    }
}
impl core::fmt::Debug for SplatCloud3dId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "SplatCloud3dId({})", self.index)
    }
}
