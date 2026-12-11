//! Rule-driven building of imported geography (shapes and maps contract, fixed rule 9): each
//! feature takes the first matching rule, and its projected geometry becomes canonical shapes in a
//! `ShapeBase`, with long lines split into valid pieces, and tiles in a `TileBase`.

use std::collections::BTreeMap;

use fixed::{Fx, WorldPos};
use serde::{Deserialize, Serialize};

use super::geo_clip::clip_area;
use super::geo_tiles::{MAX_TILE_WORK, Raster};
use super::{GeoFeature, GeoGeometry, GeoSource, ImportError, ImportReport, Projection};
use crate::coords::{raw_pos, world_pos};
use crate::shapes::{
    MAX_HOLES, MAX_RING_POINTS, MAX_SHAPE_EXTENT, Shape, ShapeBase, ShapeClass, ShapeFlags,
    ShapeId, WorldGeometry,
};
use crate::{Tile, TileBase};

/// The kind of a feature's geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum GeoKind {
    Point,
    Line,
    Area,
}

/// One rule: features whose properties match every `when` entry (`*` matches any value) and whose
/// kind is in `kinds` (empty matches every kind) become shapes of `shape` (class, flags, data)
/// and, from SB-12, tiles of `tile` (the tile, and the line width).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "RawRule", into = "RawRule")]
pub struct GeoRule {
    pub when: BTreeMap<String, String>,
    pub kinds: Vec<GeoKind>,
    pub shape: Option<(ShapeClass, ShapeFlags, u32)>,
    pub tile: Option<(Tile, Fx)>,
}

/// `GeoRule` as JSON, with the width as its raw Q16.16 integer.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRule {
    #[serde(default)]
    when: BTreeMap<String, String>,
    #[serde(default)]
    kinds: Vec<GeoKind>,
    #[serde(default)]
    shape: Option<(ShapeClass, ShapeFlags, u32)>,
    #[serde(default)]
    tile: Option<(Tile, i32)>,
}

impl From<RawRule> for GeoRule {
    fn from(raw: RawRule) -> Self {
        let tile = raw.tile.map(|(tile, width)| (tile, Fx(width)));
        GeoRule {
            when: raw.when,
            kinds: raw.kinds,
            shape: raw.shape,
            tile,
        }
    }
}

impl From<GeoRule> for RawRule {
    fn from(rule: GeoRule) -> Self {
        let tile = rule.tile.map(|(tile, width)| (tile, width.raw()));
        RawRule {
            when: rule.when,
            kinds: rule.kinds,
            shape: rule.shape,
            tile,
        }
    }
}

impl GeoRule {
    fn matches(&self, feature: &GeoFeature, kind: GeoKind) -> bool {
        (self.kinds.is_empty() || self.kinds.contains(&kind))
            && self.when.iter().all(|(key, want)| {
                feature
                    .properties
                    .get(key)
                    .is_some_and(|value| want == "*" || value == want)
            })
    }
}

/// The rules in order; the first match wins.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoRules {
    pub rules: Vec<GeoRule>,
}

/// Everything one import builds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeoImport {
    pub shapes: ShapeBase,
    pub tiles: TileBase,
    pub points: Vec<(GeoSource, ShapeClass, WorldPos)>,
    pub report: ImportReport,
}

type Raw = [i64; 2];

fn kind(geometry: &GeoGeometry) -> GeoKind {
    match geometry {
        GeoGeometry::Point(_) => GeoKind::Point,
        GeoGeometry::Line(_) => GeoKind::Line,
        GeoGeometry::Area { .. } => GeoKind::Area,
    }
}

/// Every point projected to raw world units, or the skip reason (`out_of_range` before `far`).
fn project(projection: &Projection, points: &[super::GeoCoord]) -> Result<Vec<Raw>, &'static str> {
    let projected: Vec<_> = points
        .iter()
        .map(|&c| projection.project(c).map(raw_pos))
        .collect();
    if projected.contains(&Err("out_of_range")) {
        return Err("out_of_range");
    }
    projected.into_iter().collect()
}

fn sub(a: Raw, b: Raw) -> [i128; 2] {
    [
        i128::from(b[0]) - i128::from(a[0]),
        i128::from(b[1]) - i128::from(a[1]),
    ]
}

/// Whether `b` lies on the straight way from `a` to `c` (collinear, not reversing).
fn straight(a: Raw, b: Raw, c: Raw) -> bool {
    let (u, v) = (sub(a, b), sub(b, c));
    u[0] * v[1] == u[1] * v[0] && u[0] * v[0] + u[1] * v[1] > 0
}

/// Drops repeated consecutive points and points in the middle of a straight run, around the ring
/// when `closed` (and a closing point equal to the first). Reversals stay, for `from_world` to refuse.
fn clean(points: &[Raw], closed: bool) -> Vec<Raw> {
    let mut out: Vec<Raw> = Vec::with_capacity(points.len());
    for &p in points {
        if out.last() == Some(&p) {
            continue;
        }
        if out.len() >= 2 && straight(out[out.len() - 2], out[out.len() - 1], p) {
            out.pop();
        }
        out.push(p);
    }
    while closed && out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    while closed && out.len() >= 3 {
        let n = out.len();
        if straight(out[n - 2], out[n - 1], out[0]) {
            out.pop();
        } else if straight(out[n - 1], out[0], out[1]) {
            out.remove(0);
        } else {
            break;
        }
    }
    out
}

/// Whether the points span at most `MAX_SHAPE_EXTENT` on each axis.
fn fits<'a>(points: impl IntoIterator<Item = &'a Raw>) -> bool {
    let (mut min, mut max) = ([i64::MAX; 2], [i64::MIN; 2]);
    for p in points {
        for axis in 0..2 {
            min[axis] = min[axis].min(p[axis]);
            max[axis] = max[axis].max(p[axis]);
        }
    }
    (0..2).all(|axis| max[axis] - min[axis] <= i64::from(MAX_SHAPE_EXTENT.raw()))
}

/// Exact intermediate points (rule 1) on every segment longer than `limit` on either axis, each
/// marked as a forced split.
fn subdivided(points: &[Raw], limit: i64) -> Result<Vec<(Raw, bool)>, &'static str> {
    let mut out = vec![(points[0], false)];
    for pair in points.windows(2) {
        let d = sub(pair[0], pair[1]);
        let n = (d[0].abs().max(d[1].abs()) + i128::from(limit) - 1) / i128::from(limit);
        for k in 1..n {
            let at = |axis: usize| -> Result<i64, &'static str> {
                let step = geom::round_div(k * d[axis], n).map_err(|_| "far")?;
                i64::try_from(i128::from(pair[0][axis]) + step).map_err(|_| "far")
            };
            out.push(([at(0)?, at(1)?], true));
        }
        out.push((pair[1], false));
    }
    Ok(out)
}

/// A piece of a split line: its points and its ghosts.
type Piece = (Vec<Raw>, [Option<Raw>; 2]);

/// Splits an open line (or a closed one given with its first point repeated, `wrap`) into the
/// longest runs that fit `MAX_RING_POINTS` points and `MAX_SHAPE_EXTENT`, ghosts included. A
/// one-sided line takes its neighbors' points as ghosts, so its segments are first cut to a third
/// of the extent, which guarantees a segment with both ghosts fits.
fn split(points: &[Raw], one_sided: bool, wrap: bool) -> Result<Vec<Piece>, &'static str> {
    let extent = i64::from(MAX_SHAPE_EXTENT.raw());
    let marked = subdivided(points, if one_sided { extent / 3 } else { extent })?;
    let (all, forced): (Vec<Raw>, Vec<bool>) = marked.into_iter().unzip();
    let n = all.len();
    let ghosts = |s: usize, e: usize| -> [Option<Raw>; 2] {
        if !one_sided {
            return [None, None];
        }
        let before = if s > 0 {
            Some(all[s - 1])
        } else {
            wrap.then(|| all[n - 2])
        };
        let after = if e + 1 < n {
            Some(all[e + 1])
        } else {
            wrap.then(|| all[1])
        };
        [before, after]
    };
    let (mut pieces, mut s) = (Vec::new(), 0);
    while s + 1 < n {
        let mut e = s + 1;
        while e + 1 < n && !forced[e] && e + 1 - s < MAX_RING_POINTS {
            let ghost = ghosts(s, e + 1);
            if !fits(all[s..=e + 1].iter().chain(ghost.iter().flatten())) {
                break;
            }
            e += 1;
        }
        pieces.push((all[s..=e].to_vec(), ghosts(s, e)));
        s = e;
    }
    Ok(pieces)
}

fn shape_of(
    spec: (ShapeClass, ShapeFlags, u32),
    geometry: WorldGeometry,
) -> Result<Shape, &'static str> {
    Shape::from_world(spec.0, spec.1, spec.2, geometry).map_err(|_| "invalid_geometry")
}

/// The shapes one feature becomes and the rings repair dropped clipping it, or the reason it is
/// skipped.
fn shapes_for(
    spec: (ShapeClass, ShapeFlags, u32),
    projection: &Projection,
    geometry: &GeoGeometry,
) -> Result<(Vec<Shape>, u32), &'static str> {
    match geometry {
        GeoGeometry::Point(_) => Ok((Vec::new(), 0)),
        GeoGeometry::Line(line) => {
            let raw = project(projection, line)?;
            let closed = raw.len() >= 4 && raw.first() == raw.last();
            let mut points = clean(&raw, closed);
            if points.len() < if closed { 3 } else { 2 } {
                return Err("invalid_geometry");
            }
            if closed && points.len() <= MAX_RING_POINTS && fits(&points) {
                let points = points.into_iter().map(world_pos).collect();
                let geometry = WorldGeometry::Polyline {
                    points,
                    closed: true,
                    ghost: [None, None],
                };
                return Ok((vec![shape_of(spec, geometry)?], 0));
            }
            if closed {
                points.push(points[0]);
            }
            let one_sided = spec.1.contains(ShapeFlags::ONE_SIDED);
            let pieces = split(&points, one_sided, closed)?;
            let shapes = pieces
                .into_iter()
                .map(|(points, ghost)| {
                    let points = points.into_iter().map(world_pos).collect();
                    let ghost = ghost.map(|g| g.map(world_pos));
                    shape_of(
                        spec,
                        WorldGeometry::Polyline {
                            points,
                            closed: false,
                            ghost,
                        },
                    )
                })
                .collect::<Result<_, _>>()?;
            Ok((shapes, 0))
        }
        GeoGeometry::Area { outer, holes } => {
            let ring = |ring: &[super::GeoCoord]| -> Result<Vec<Raw>, &'static str> {
                let ring = clean(&project(projection, ring)?, true);
                (ring.len() >= 3).then_some(ring).ok_or("invalid_geometry")
            };
            let outer = ring(outer)?;
            let holes = holes
                .iter()
                .map(|h| ring(h))
                .collect::<Result<Vec<_>, _>>()?;
            // Bounded before validation, so its cost (all hole pairs) stays bounded per feature.
            let rings = || std::iter::once(&outer).chain(&holes);
            if holes.len() > MAX_HOLES || rings().any(|r| r.len() > MAX_RING_POINTS) {
                return Err("oversized");
            }
            let to_world = |ring: Vec<Raw>| ring.into_iter().map(world_pos).collect();
            let filled = |(outer, holes): (Vec<Raw>, Vec<Vec<Raw>>)| {
                let holes = holes.into_iter().map(to_world).collect();
                let outer = to_world(outer);
                shape_of(spec, WorldGeometry::Filled { outer, holes })
            };
            if rings().all(fits) {
                return Ok((vec![filled((outer, holes))?], 0));
            }
            let clipped = clip_area(&outer, &holes)?;
            let shapes = clipped.pieces.into_iter().map(filled);
            Ok((shapes.collect::<Result<_, _>>()?, clipped.dropped))
        }
    }
}

/// Builds shapes, tiles and points from features in canonical order (rule 9): features apply in
/// (matched rule index, input order), and shapes take IDs from 1 in that order. A feature that
/// matches no rule is skipped as `unmatched`; one that cannot be built is skipped with its reason
/// and adds nothing. `report.matched` counts the features each rule built.
pub fn build(
    features: &[GeoFeature],
    projection: &Projection,
    rules: &GeoRules,
) -> Result<GeoImport, ImportError> {
    build_with_tile_budget(features, projection, rules, MAX_TILE_WORK)
}

/// `build` with tile rasterization allowed `budget` work instead of `MAX_TILE_WORK`, so tests can
/// reach the limit cheaply.
#[doc(hidden)]
pub fn build_with_tile_budget(
    features: &[GeoFeature],
    projection: &Projection,
    rules: &GeoRules,
    budget: u64,
) -> Result<GeoImport, ImportError> {
    let mut report = ImportReport::default();
    let mut order = Vec::new();
    for (index, feature) in features.iter().enumerate() {
        let kind = kind(&feature.geometry);
        match rules
            .rules
            .iter()
            .position(|rule| rule.matches(feature, kind))
        {
            Some(rule) => order.push((rule, index)),
            None => report.skip("unmatched"),
        }
    }
    order.sort_unstable();
    let (mut shapes, mut points, mut raster) = (Vec::new(), Vec::new(), Raster::new(budget));
    for (rule_index, index) in order {
        let (rule, feature) = (&rules.rules[rule_index], &features[index]);
        let built = match (&feature.geometry, rule.shape) {
            (_, None) => Ok((Vec::new(), 0)),
            (GeoGeometry::Point(at), Some((class, ..))) => project(projection, &[*at]).map(|raw| {
                points.push((feature.source.clone(), class, world_pos(raw[0])));
                (Vec::new(), 0)
            }),
            (geometry, Some(spec)) => shapes_for(spec, projection, geometry),
        };
        // Tiles from the projected geometry, as lines or as rings; points set no tiles.
        let tiles = match (&feature.geometry, rule.tile) {
            (GeoGeometry::Line(line), Some(_)) => project(projection, line).map(|p| vec![p]),
            (GeoGeometry::Area { outer, holes }, Some(_))
                if holes.len() > MAX_HOLES
                    || std::iter::once(outer)
                        .chain(holes)
                        .any(|r| r.len() > MAX_RING_POINTS) =>
            {
                Err("oversized")
            }
            (GeoGeometry::Area { outer, holes }, Some(_)) => std::iter::once(outer)
                .chain(holes)
                .map(|ring| project(projection, ring))
                .collect(),
            _ => Ok(Vec::new()),
        };
        match built.and_then(|built| tiles.map(|tiles| (built, tiles))) {
            Ok(((built, dropped), tiles)) => {
                match (&feature.geometry, rule.tile) {
                    (GeoGeometry::Line(_), Some((tile, width))) => {
                        raster.line(&tiles[0], width, tile)?
                    }
                    (GeoGeometry::Area { .. }, Some((tile, _))) => raster.area(&tiles, tile)?,
                    _ => (),
                }
                *report.matched.entry(rule_index as u32).or_default() += 1;
                shapes.extend(built);
                for _ in 0..dropped {
                    report.skip("repair_dropped");
                }
            }
            Err(reason) => report.skip(reason),
        }
    }
    let error = |e: &dyn std::fmt::Debug| ImportError::new("geo build", format!("{e:?}"));
    let shapes = (1..).map(ShapeId).zip(shapes).collect();
    Ok(GeoImport {
        shapes: ShapeBase::new(shapes).map_err(|e| error(&e))?,
        tiles: TileBase::new(raster.chunks()).map_err(|e| error(&e))?,
        points,
        report,
    })
}
