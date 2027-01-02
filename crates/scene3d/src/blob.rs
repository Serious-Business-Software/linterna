//! Conversion from a scene-file blob to the fixed-point geometry used by the renderer.

use crate::{BlobPartDoc, DecimalFx};
use fixed::{Affine3, Fx, QuatFx, Vec3Fx};
use game::d3::Blob3;

pub(crate) fn scaled_blob(
    blend: DecimalFx,
    parts: &[BlobPartDoc],
    scale: Fx,
    rotation: QuatFx,
) -> Result<Blob3, &'static str> {
    let scaled = |value: DecimalFx| {
        let raw = (i64::from(value.0.raw()) * i64::from(scale.raw())) >> 16;
        i32::try_from(raw)
            .map(Fx)
            .map_err(|_| "scaled part or blend exceeds the fixed-point range")
    };
    let point = |[x, y, z]: [DecimalFx; 3]| -> Result<Vec3Fx, &str> {
        Ok(Vec3Fx::new(scaled(x)?, scaled(y)?, scaled(z)?))
    };
    let mut blob = Blob3::new(scaled(blend)?);
    for part in parts {
        let from: Vec3Fx = point(part.from)?;
        let to: Vec3Fx = point(part.to.unwrap_or(part.from))?;
        let radius = scaled(part.radius)?;
        if radius <= Fx::ZERO {
            return Err("a part radius rounds to zero at world scale");
        }
        // The renderer represents a capsule as its first point plus the displacement to the second.
        let span = [(from.x, to.x), (from.y, to.y), (from.z, to.z)];
        if span
            .iter()
            .any(|(a, b)| i32::try_from(i64::from(b.raw()) - i64::from(a.raw())).is_err())
        {
            return Err("a scaled capsule span exceeds the fixed-point range");
        }
        blob.capsule(from, to, radius, 0)
            .map_err(|_| "too many parts")?;
    }
    let bounds = blob
        .checked_bounds()
        .ok_or("scaled blob bounds exceed the fixed-point range")?;
    let turn = Affine3::from_trs(Vec3Fx::ZERO, rotation, Vec3Fx::ONE);
    bounds
        .checked_transformed_bounds(turn)
        .ok_or("rotated bounds exceed the fixed-point range")?;
    Ok(blob)
}
