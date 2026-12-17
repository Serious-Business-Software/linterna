//! Heat maps (rule 18): a map's positions binned into cells of an exact decimal size, as JSON and as a PNG.

use crate::error::GoalsError;
use crate::file::HeatMapSpec;
use crate::metrics::UNMAPPED;
use crate::param::decimal;
use crate::record::RunRecord;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The pixels of one cell's square block in the PNG.
pub const BLOCK: u32 = 4;

/// A map's counts. `counts` is row-major from the highest y (the image's top, as world y grows up) to the lowest;
/// cell `[c, r]` covers `origin + [c, rows - 1 - r] * cell` up to the next cell, edges half-open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeatMap {
    pub name: String,
    pub cell: String,
    /// The lowest corner, in world units: the spec's bounds' minimum, or the lowest position.
    pub origin: [String; 2],
    pub columns: u32,
    pub rows: u32,
    pub counts: Vec<u32>,
    /// The highest count (the ramp's top) and the positions binned.
    pub max: u32,
    pub total: u32,
    /// Positions of events with no position, and positions outside the spec's bounds.
    pub unmapped: u32,
    pub outside: u32,
}

/// A decimal in the common scale, where a world unit is `65536 * 10^9` (Q16.16 times 10^9), so positions and
/// decimals of up to 9 places are both exact.
fn scaled(s: &str) -> Result<i128, GoalsError> {
    let (v, places) = decimal(s).map_err(|e| GoalsError::invalid("report.heat_maps", e))?;
    Ok(i128::from(v) * 10i128.pow(9 - places) * 65536)
}

/// A Q16.16 coordinate as an exact decimal (at most 16 places).
fn world(raw: i64) -> String {
    let v = i128::from(raw) * 152_587_890_625; // 10^16 / 65536
    let (sign, a) = (if v < 0 { "-" } else { "" }, v.unsigned_abs());
    let (int, frac) = (a / 10u128.pow(16), a % 10u128.pow(16));
    match frac {
        0 => format!("{sign}{int}"),
        _ => format!(
            "{sign}{int}.{}",
            format!("{frac:016}").trim_end_matches('0')
        ),
    }
}

/// The colour of `count` on a ramp whose top is `max`: transparent for 0, else from blue (1) to yellow (`max`).
pub fn ramp(count: u32, max: u32) -> [u8; 4] {
    if count == 0 {
        return [0; 4];
    }
    let t = match max {
        0 | 1 => 255,
        _ => 1 + u64::from(count.min(max) - 1) * 254 / u64::from(max - 1),
    };
    [t as u8, (t * t / 255) as u8, (255 - t) as u8, 255]
}

impl HeatMap {
    /// Bins the positions of heat map `map` in `records` (rule 18).
    pub fn build(
        spec: &HeatMapSpec,
        map: u16,
        records: &[RunRecord],
    ) -> Result<HeatMap, GoalsError> {
        let cell = scaled(&spec.cell)?;
        let all = records
            .iter()
            .flat_map(|r| &r.positions)
            .filter(|(m, _)| *m == map);
        let (mapped, unmapped): (Vec<[i64; 2]>, Vec<[i64; 2]>) =
            all.map(|(_, p)| *p).partition(|p| *p != UNMAPPED);
        let points: Vec<[i128; 2]> = mapped
            .iter()
            .map(|p| p.map(|v| i128::from(v) * 1_000_000_000))
            .collect();
        let (lo, size, origin) = match &spec.bounds {
            Some([lo, hi]) => {
                let (lo_s, hi_s) = (
                    [scaled(&lo[0])?, scaled(&lo[1])?],
                    [scaled(&hi[0])?, scaled(&hi[1])?],
                );
                let size = [0, 1].map(|a| (hi_s[a] - lo_s[a] + cell - 1) / cell);
                (lo_s, size, lo.clone())
            }
            None if mapped.is_empty() => ([0, 0], [0, 0], ["0".to_string(), "0".to_string()]),
            None => {
                let low = [0, 1].map(|a| mapped.iter().map(|p| p[a]).min().unwrap_or(0));
                let lo_s = low.map(|v| i128::from(v) * 1_000_000_000);
                let size = [0, 1].map(|a| {
                    points
                        .iter()
                        .map(|p| (p[a] - lo_s[a]) / cell)
                        .max()
                        .unwrap_or(0)
                        + 1
                });
                (lo_s, size, low.map(world))
            }
        };
        let [columns, rows] = size.map(|n| u32::try_from(n).unwrap_or(u32::MAX));
        if u64::from(columns) * u64::from(rows) > 1 << 22 {
            let reason = format!("{columns} by {rows} cells is more than 4194304");
            return Err(GoalsError::invalid("report.heat_maps", reason));
        }
        let mut counts = vec![0u32; (columns * rows) as usize];
        let mut outside = 0;
        for p in &points {
            let at = [0, 1].map(|a| (p[a] - lo[a]).div_euclid(cell));
            if at[0] < 0 || at[1] < 0 || at[0] >= size[0] || at[1] >= size[1] {
                outside += 1;
                continue;
            }
            counts[((rows as i128 - 1 - at[1]) * columns as i128 + at[0]) as usize] += 1;
        }
        Ok(HeatMap {
            name: spec.name.clone(),
            cell: spec.cell.clone(),
            origin,
            columns,
            rows,
            max: counts.iter().copied().max().unwrap_or(0),
            total: counts.iter().sum(),
            counts,
            unmapped: unmapped.len() as u32,
            outside,
        })
    }

    /// The PNG: a `BLOCK` by `BLOCK` square per cell, coloured by `ramp`.
    pub fn png(&self) -> Result<Vec<u8>, GoalsError> {
        let (w, h) = (self.columns * BLOCK, self.rows * BLOCK);
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let count = self.counts[((y / BLOCK) * self.columns + x / BLOCK) as usize];
                pixels.extend_from_slice(&ramp(count, self.max));
            }
        }
        let failed =
            |e: png::EncodingError| GoalsError::Other(format!("heat map {}: {e}", self.name));
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, w.max(1), h.max(1));
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(failed)?;
        let blank = [0u8; 4];
        writer
            .write_image_data(if pixels.is_empty() { &blank } else { &pixels })
            .map_err(failed)?;
        writer.finish().map_err(failed)?;
        Ok(out)
    }

    /// Writes `heat-<name>.json` and `heat-<name>.png` into `dir`.
    pub fn write(&self, dir: &Path) -> Result<(PathBuf, PathBuf), GoalsError> {
        let (json, png) = (
            dir.join(format!("heat-{}.json", self.name)),
            dir.join(format!("heat-{}.png", self.name)),
        );
        let text =
            serde_json::to_string_pretty(self).map_err(|e| GoalsError::Other(e.to_string()))?;
        for (path, bytes) in [(&json, text.into_bytes()), (&png, self.png()?)] {
            std::fs::write(path, bytes).map_err(|e| GoalsError::File {
                path: path.display().to_string(),
                reason: e.to_string(),
            })?;
        }
        Ok((json, png))
    }
}
