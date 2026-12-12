//! The text of `cargo xtask import-map` (shapes and maps contract, fixed rule 9): its decimal
//! arguments, its four output files and the loaders for the two base files. Everything here is a
//! pure function of strings; the command itself does the file reading and writing.

use std::collections::BTreeMap;
use std::sync::Arc;

use fixed::{Fx, WorldPos};
use serde_json::{Value, json};

use super::{
    GeoCoord, GeoKey, GeoRules, GeoSource, ImportError, ImportReport, Projection, build,
    parse_decimal_e7, parse_geojson, parse_overpass,
};
use crate::coords::{raw_pos, world_pos};
use crate::shapes::{Shape, ShapeBase, ShapeId, ShapeLayer};
use crate::{Chunk, ChunkCoord, TileBase};

/// The input format of an import.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeoFormat {
    GeoJson,
    Overpass,
}

/// The four files an import writes, byte-identical for the same input and arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportFiles {
    /// `shapes.base.json`: `[id, shape]` pairs in ascending ID, loaded by `load_shape_base`.
    pub shapes: String,
    /// `tiles.base.json`: `[chunk, tiles]` pairs in ascending chunk, loaded by `load_tile_base`.
    pub tiles: String,
    /// `points.json`: each point's source, class and raw world position, in application order.
    pub points: String,
    /// `report.txt`: features matched per rule and skipped per reason, parsing included.
    pub report: String,
}

fn arg_error(name: &str, message: impl Into<String>) -> ImportError {
    ImportError::new(format!("--{name}"), message)
}

/// Two exact decimals separated by a comma, in 1e-7 units.
fn pair(name: &str, text: &str) -> Result<[i64; 2], ImportError> {
    let (a, b) = text
        .split_once(',')
        .ok_or_else(|| arg_error(name, "expected <a>,<b>"))?;
    let parse = |v: &str| parse_decimal_e7(v.trim()).map_err(|m| arg_error(name, m));
    Ok([parse(a)?, parse(b)?])
}

/// A decimal in 1e-7 units as raw Q16.16, rounded by rule 1.
fn raw_units(name: &str, e7: i64) -> Result<i64, ImportError> {
    let raw = geom::round_div(i128::from(e7) << 16, 10_000_000);
    raw.ok()
        .and_then(|raw| i64::try_from(raw).ok())
        .ok_or_else(|| arg_error(name, "out of range"))
}

/// The projection the arguments describe: `--origin <lat>,<lon>` (Local) or `--planar
/// <north>,<east>` (Planar), with `--units-per-meter` (default 1) and `--world-origin <x>,<y>` in
/// world units (default 0,0). Every value goes through the exact decimal reader, never `f64`.
pub fn projection_args(
    origin: Option<&str>,
    planar: Option<&str>,
    units_per_meter: Option<&str>,
    world_origin: Option<&str>,
) -> Result<Projection, ImportError> {
    let upm = match units_per_meter {
        Some(text) => {
            let e7 = parse_decimal_e7(text).map_err(|m| arg_error("units-per-meter", m))?;
            let raw = raw_units("units-per-meter", e7)?;
            Fx(i32::try_from(raw)
                .ok()
                .filter(|&r| r > 0)
                .ok_or_else(|| arg_error("units-per-meter", "must be positive and fit Q16.16"))?)
        }
        None => Fx::ONE,
    };
    let world_origin = match world_origin {
        Some(text) => {
            let [x, y] = pair("world-origin", text)?;
            let raw = [raw_units("world-origin", x)?, raw_units("world-origin", y)?];
            let pos = world_pos(raw);
            if raw_pos(pos) != raw {
                return Err(arg_error("world-origin", "out of range"));
            }
            pos
        }
        None => WorldPos::default(),
    };
    let coord = |[lat_e7, lon_e7]: [i64; 2]| GeoCoord { lat_e7, lon_e7 };
    match (origin, planar) {
        (Some(text), None) => Ok(Projection::Local {
            origin: coord(pair("origin", text)?),
            world_origin,
            units_per_meter: upm,
        }),
        (None, Some(text)) => Ok(Projection::Planar {
            origin: coord(pair("planar", text)?),
            world_origin,
            units_per_meter: upm,
        }),
        _ => Err(arg_error(
            "origin",
            "give exactly one of --origin and --planar",
        )),
    }
}

fn source_json(source: &GeoSource) -> Value {
    match source {
        GeoSource::Feature(None) => json!({ "feature": null }),
        GeoSource::Feature(Some(GeoKey::Int(id))) => json!({ "feature": id }),
        GeoSource::Feature(Some(GeoKey::Text(id))) => json!({ "feature": id }),
        GeoSource::Node(id) => json!({ "node": id }),
        GeoSource::Way(id) => json!({ "way": id }),
        GeoSource::Relation(id) => json!({ "relation": id }),
    }
}

fn report_text(parsed: &ImportReport, built: &ImportReport) -> String {
    let mut skipped = parsed.skipped.clone();
    for (reason, count) in &built.skipped {
        *skipped.entry(reason.clone()).or_default() += count;
    }
    let matched = built
        .matched
        .iter()
        .map(|(rule, n)| format!("matched rule {rule}: {n}\n"));
    let skipped = skipped
        .iter()
        .map(|(reason, n)| format!("skipped {reason}: {n}\n"));
    matched.chain(skipped).collect()
}

fn json_error(context: &str, e: serde_json::Error) -> ImportError {
    ImportError::new(context, e.to_string())
}

/// Parses, builds and renders one import.
pub fn import_map(
    format: GeoFormat,
    input: &str,
    rules: &str,
    projection: &Projection,
) -> Result<ImportFiles, ImportError> {
    let rules: GeoRules = serde_json::from_str(rules).map_err(|e| json_error("rules", e))?;
    let (features, parsed) = match format {
        GeoFormat::GeoJson => parse_geojson(input)?,
        GeoFormat::Overpass => parse_overpass(input)?,
    };
    let built = build(&features, projection, &rules)?;
    let layer = ShapeLayer::with_base(Arc::new(built.shapes));
    let shapes: Vec<(ShapeId, &Shape)> = layer.iter().collect();
    let tiles: Vec<(&ChunkCoord, &Chunk)> = built.tiles.chunks().iter().collect();
    let points: Vec<Value> = built
        .points
        .iter()
        .map(|(source, class, at)| {
            json!({ "source": source_json(source), "class": class.0, "at": raw_pos(*at) })
        })
        .collect();
    let text = |value: Result<String, serde_json::Error>| value.map(|t| t + "\n");
    Ok(ImportFiles {
        shapes: text(serde_json::to_string(&shapes)).map_err(|e| json_error("shapes", e))?,
        tiles: text(serde_json::to_string(&tiles)).map_err(|e| json_error("tiles", e))?,
        points: text(serde_json::to_string(&points)).map_err(|e| json_error("points", e))?,
        report: report_text(&parsed, &built.report),
    })
}

/// Loads `shapes.base.json`, validating every shape.
pub fn load_shape_base(json: &str) -> Result<ShapeBase, ImportError> {
    let shapes: Vec<(ShapeId, Shape)> =
        serde_json::from_str(json).map_err(|e| json_error("shapes.base.json", e))?;
    ShapeBase::new(shapes).map_err(|e| ImportError::new("shapes.base.json", e.to_string()))
}

/// Loads `tiles.base.json`.
pub fn load_tile_base(json: &str) -> Result<TileBase, ImportError> {
    let chunks: Vec<(ChunkCoord, Chunk)> =
        serde_json::from_str(json).map_err(|e| json_error("tiles.base.json", e))?;
    let count = chunks.len();
    let chunks: BTreeMap<ChunkCoord, Chunk> = chunks.into_iter().collect();
    if chunks.len() != count {
        return Err(ImportError::new("tiles.base.json", "a chunk appears twice"));
    }
    TileBase::new(chunks).map_err(|e| ImportError::new("tiles.base.json", format!("{e:?}")))
}
