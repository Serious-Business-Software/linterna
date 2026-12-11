//! Integer projections from geographic input to world positions (shapes and maps contract, fixed
//! rule 9): a local equirectangular mapping around an origin, and a planar mode for meters.

use super::GeoCoord;
use fixed::{Angle, CHUNK_SHIFT, Fx, WorldPos};
use geom::round_div;

/// Meters per degree of latitude times 10^6; with input in 1e-7 degrees, products divide by 10^13.
const METERS_PER_DEGREE_E9: i128 = 111_319_490_793;
/// How far a projected point may lie from the world origin, in meters, on either axis.
const FAR_METERS: i128 = 100_000;

/// How geographic input maps to the world. Local takes degrees of latitude and longitude around
/// `origin`; Planar takes northing and easting meters (in `GeoCoord`'s `lat_e7` and `lon_e7`) and
/// subtracts `origin` first, so national grid coordinates map near `world_origin`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Projection {
    Local {
        origin: GeoCoord,
        world_origin: WorldPos,
        units_per_meter: Fx,
    },
    Planar {
        origin: GeoCoord,
        world_origin: WorldPos,
        units_per_meter: Fx,
    },
}

impl Projection {
    /// The world position of `coord`, or the reason its feature is skipped: `out_of_range` for a
    /// Local coordinate past 90 degrees of latitude or 180 of longitude, `far` for a point more
    /// than 100 km from the world origin on either axis.
    pub fn project(&self, coord: GeoCoord) -> Result<WorldPos, &'static str> {
        let far = "far";
        let (x, y, world_origin, upm) = match *self {
            Projection::Local {
                origin,
                world_origin,
                units_per_meter,
            } => {
                let in_range = |v: i64, limit: i64| (-limit..=limit).contains(&v);
                if !in_range(coord.lat_e7, 900_000_000) || !in_range(coord.lon_e7, 1_800_000_000) {
                    return Err("out_of_range");
                }
                let upm = i128::from(units_per_meter.raw());
                let bits =
                    round_div(i128::from(origin.lat_e7) << 32, 3_600_000_000).map_err(|_| far)?;
                let cos = i128::from(Angle(bits.rem_euclid(1 << 32) as u32).cos().raw());
                let dlat = i128::from(coord.lat_e7) - i128::from(origin.lat_e7);
                let dlon = i128::from(coord.lon_e7) - i128::from(origin.lon_e7);
                let scale = 10_i128.pow(13);
                let y = round_div(dlat * METERS_PER_DEGREE_E9 * upm, scale);
                let x = round_div(dlon * METERS_PER_DEGREE_E9 * cos * upm, scale * 65_536);
                (x.map_err(|_| far)?, y.map_err(|_| far)?, world_origin, upm)
            }
            Projection::Planar {
                origin,
                world_origin,
                units_per_meter,
            } => {
                let upm = i128::from(units_per_meter.raw());
                let axis =
                    |v: i64, o: i64| round_div((i128::from(v) - i128::from(o)) * upm, 10_000_000);
                let y = axis(coord.lat_e7, origin.lat_e7).map_err(|_| far)?;
                let x = axis(coord.lon_e7, origin.lon_e7).map_err(|_| far)?;
                (x, y, world_origin, upm)
            }
        };
        let limit = FAR_METERS * upm;
        if x.abs() > limit || y.abs() > limit {
            return Err(far);
        }
        let axis = |i: usize, d: i128| {
            let raw = (i128::from(world_origin.chunk[i]) << CHUNK_SHIFT)
                + i128::from(world_origin.local[i].raw())
                + d;
            let chunk = i32::try_from(raw >> CHUNK_SHIFT).map_err(|_| far)?;
            Ok((chunk, Fx((raw & ((1 << CHUNK_SHIFT) - 1)) as i32)))
        };
        let ((cx, lx), (cy, ly)) = (axis(0, x)?, axis(1, y)?);
        Ok(WorldPos {
            chunk: [cx, cy],
            local: [lx, ly],
        })
    }
}
