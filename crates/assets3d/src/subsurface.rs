//! Which materials light goes into and comes out of again, such as skin: the chunk `SUBS`. In a GLB file they are those
//! with both `KHR_materials_diffuse_transmission` and `KHR_materials_volume`.

use crate::l3d::Enc;
use crate::l3d_dec::Dec;
use crate::l3d2::L3dView;
use crate::l3d2_meta::ensure;
use crate::schema::{GlbMaterial, JsonDecimal};
use crate::{Asset3dError, ParsedGlb, parse_and_validate_glb};

/// The name of the chunk. Readers that do not know it skip it, and draw the material without this.
pub const SUBSURFACE_TAG: [u8; 4] = *b"SUBS";
const VERSION: u16 = 1;
const RECORD_LEN: usize = 20;
/// The two extensions, which only mean this together.
pub const SUBSURFACE_EXTENSIONS: [&str; 2] =
    ["KHR_materials_diffuse_transmission", "KHR_materials_volume"];

/// How light moves in one material of a model. It is for the picture alone: no simulation reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Subsurface3d {
    /// Which of the model's materials it is.
    pub material: u16,
    /// The share of the light that comes out on the other side of something thin, of 65,535.
    pub through: u16,
    /// What the material makes of that light, of 65,535 each for red, green and blue.
    pub tint: [u16; 3],
    /// What is left of white light after `distance`, of 65,535 each.
    pub color: [u16; 3],
    /// In millionths of a unit of the world, above 0.
    pub distance: u32,
}

impl Subsurface3d {
    /// The materials of a GLB file that have it, in rising order.
    pub fn from_glb(bytes: &[u8]) -> Result<Vec<Self>, Asset3dError> {
        let glb = parse_and_validate_glb(bytes)?;
        let materials = (0u16..).zip(&glb.root.materials);
        let found = materials.filter_map(|(i, m)| of_material(i, m).transpose());
        found.collect()
    }

    /// The bytes of the chunk.
    pub fn encode(list: &[Self]) -> Result<Vec<u8>, Asset3dError> {
        check(list)?;
        let mut e = Enc(Vec::with_capacity(4 + RECORD_LEN * list.len()));
        e.u16(VERSION);
        e.u16(list.len() as u16);
        for one in list {
            e.u16(one.material);
            e.u16(one.through);
            one.tint.into_iter().for_each(|v| e.u16(v));
            one.color.into_iter().for_each(|v| e.u16(v));
            e.u32(one.distance);
        }
        Ok(e.0)
    }
}

fn check(list: &[Subsurface3d]) -> Result<(), Asset3dError> {
    ensure(!list.is_empty(), "subsurface without a material")?;
    ensure(list.len() <= usize::from(u16::MAX), "subsurface count")?;
    let rising = list.windows(2).all(|w| w[0].material < w[1].material);
    ensure(rising, "subsurface material order")?;
    let deep = list.iter().all(|s| s.distance > 0);
    ensure(deep, "subsurface distance")
}

impl L3dView<'_> {
    /// The materials that light goes into, or none if the pack has none.
    pub fn subsurface(&self) -> Result<Vec<Subsurface3d>, Asset3dError> {
        if self.chunk_entry(SUBSURFACE_TAG).is_none() {
            return Ok(Vec::new());
        }
        let raw = self.chunk_bytes(SUBSURFACE_TAG)?;
        let mut d = Dec(&raw);
        ensure(d.u16()? == VERSION, "subsurface version")?;
        let count = usize::from(d.u16()?);
        ensure(raw.len() == 4 + RECORD_LEN * count, "subsurface length")?;
        let mut list = Vec::with_capacity(count);
        for _ in 0..count {
            list.push(Subsurface3d {
                material: d.u16()?,
                through: d.u16()?,
                tint: [d.u16()?, d.u16()?, d.u16()?],
                color: [d.u16()?, d.u16()?, d.u16()?],
                distance: d.u32()?,
            });
        }
        check(&list)?;
        Ok(list)
    }
}

fn share(v: &JsonDecimal) -> Result<u16, Asset3dError> {
    let scaled = v.to_scaled(65_535)?;
    u16::try_from(scaled).map_err(|_| Asset3dError::DecimalOutOfRange(v.as_str().to_owned()))
}

fn color(given: Option<&[JsonDecimal; 3]>) -> Result<[u16; 3], Asset3dError> {
    given.map_or(Ok([u16::MAX; 3]), |[r, g, b]| {
        Ok([share(r)?, share(g)?, share(b)?])
    })
}

fn of_material(i: u16, m: &GlbMaterial) -> Result<Option<Subsurface3d>, Asset3dError> {
    let ext = m.extensions.as_ref();
    let (Some(out), Some(volume)) = (
        ext.and_then(|e| e.diffuse_transmission.as_ref()),
        ext.and_then(|e| e.volume.as_ref()),
    ) else {
        return Ok(None);
    };
    let (Some(factor), Some(distance)) = (&out.factor, &volume.attenuation_distance) else {
        return Ok(None);
    };
    let thickness = volume.thickness_factor.as_ref();
    let thick = thickness.map(|t| t.to_scaled(1_000_000)).transpose()?;
    let (through, distance) = (share(factor)?, distance.to_scaled(1_000_000)?);
    // Without a thickness the material is a thin sheet, which is another thing.
    if thick.unwrap_or(0) <= 0 || through == 0 || distance <= 0 {
        return Ok(None);
    }
    Ok(Some(Subsurface3d {
        material: i,
        through,
        tint: color(out.color_factor.as_ref())?,
        color: color(volume.attenuation_color.as_ref())?,
        distance: u32::try_from(distance).unwrap_or(u32::MAX),
    }))
}

/// Whether this is one of the two extensions and all that the file says with it is used.
pub(crate) fn reads_all(glb: &ParsedGlb<'_>, extension: &str) -> bool {
    let all = |m: &GlbMaterial| {
        let Some(e) = &m.extensions else {
            return true;
        };
        let (out, volume) = (e.diffuse_transmission.as_ref(), e.volume.as_ref());
        let plain = out.is_none_or(|o| o.texture.is_none() && o.color_texture.is_none())
            && volume.is_none_or(|v| v.thickness_texture.is_none());
        let none = out.is_none() && volume.is_none();
        none || (plain && matches!(of_material(0, m), Ok(Some(_))))
    };
    SUBSURFACE_EXTENSIONS.contains(&extension) && glb.root.materials.iter().all(all)
}
