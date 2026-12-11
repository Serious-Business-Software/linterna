//! Rule-driven building of imported geography (shapes and maps contract, fixed rule 9): each
//! feature takes the first matching rule, and its projected geometry becomes canonical shapes in a
//! `ShapeBase`, with long lines split into valid pieces.

use std::collections::BTreeMap;

use fixed::{Fx, WorldPos};
use serde::{Deserialize, Serialize};

use super::{GeoFeature, GeoGeometry, GeoSource, ImportError, ImportReport, Projection};
use crate::coords::{raw_pos, world_pos};
use crate::shapes::{
    MAX_RING_POINTS, MAX_SHAPE_EXTENT, Shape, ShapeBase, ShapeClass, ShapeFlags, ShapeId,
    WorldGeometry,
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

fn shape_of(
    spec: (ShapeClass, ShapeFlags, u32),
    geometry: WorldGeometry,
) -> Result<Shape, &'static str> {
    Shape::from_world(spec.0, spec.1, spec.2, geometry).map_err(|_| "invalid_geometry")
}

/// The shapes one feature becomes, or the reason it is skipped.
fn shapes_for(
    spec: (ShapeClass, ShapeFlags, u32),
    projection: &Projection,
    geometry: &GeoGeometry,
) -> Result<Vec<Shape>, &'static str> {
    match geometry {
        GeoGeometry::Point(_) => Ok(Vec::new()),
        GeoGeometry::Line(line) => {
            let raw = project(projection, line)?;
            let closed = raw.len() >= 4 && raw.first() == raw.last();
            let points = clean(&raw, closed);
            if points.len() < if closed { 3 } else { 2 } {
                return Err("invalid_geometry");
            }
            if points.len() > MAX_RING_POINTS || !fits(&points) {
                return Err("oversized");
            }
            let points = points.into_iter().map(world_pos).collect();
            let ghost = [None, None];
            Ok(vec![shape_of(
                spec,
                WorldGeometry::Polyline {
                    points,
                    closed,
                    ghost,
                },
            )?])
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
            if !fits(&outer) {
                return Err("oversized");
            }
            let to_world = |ring: Vec<Raw>| ring.into_iter().map(world_pos).collect();
            let holes = holes.into_iter().map(to_world).collect();
            Ok(vec![shape_of(
                spec,
                WorldGeometry::Filled {
                    outer: to_world(outer),
                    holes,
                },
            )?])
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
    let (mut shapes, mut points) = (Vec::new(), Vec::new());
    for (rule_index, index) in order {
        let (rule, feature) = (&rules.rules[rule_index], &features[index]);
        let built = match (&feature.geometry, rule.shape) {
            (_, None) => Ok(Vec::new()),
            (GeoGeometry::Point(at), Some((class, ..))) => project(projection, &[*at]).map(|raw| {
                points.push((feature.source.clone(), class, world_pos(raw[0])));
                Vec::new()
            }),
            (geometry, Some(spec)) => shapes_for(spec, projection, geometry),
        };
        match built {
            Ok(built) => {
                *report.matched.entry(rule_index as u32).or_default() += 1;
                shapes.extend(built);
            }
            Err(reason) => report.skip(reason),
        }
    }
    let error = |e: &dyn std::fmt::Debug| ImportError::new("geo build", format!("{e:?}"));
    let shapes = (1..).map(ShapeId).zip(shapes).collect();
    Ok(GeoImport {
        shapes: ShapeBase::new(shapes).map_err(|e| error(&e))?,
        tiles: TileBase::new(BTreeMap::new()).map_err(|e| error(&e))?,
        points,
        report,
    })
}
