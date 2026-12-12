//! Overpass JSON input (shapes and maps contract, fixed rule 9): tagged nodes as points, tagged ways
//! as lines or (closed) areas, and multipolygon relations assembled from their member ways.

use super::geo::{OutputBudget, number_parts, parse_decimal_e7};
use super::{GeoCoord, GeoFeature, GeoGeometry, GeoSource, ImportError, ImportReport};
use serde::Deserialize;
use serde_json::value::RawValue;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
struct RawDocument<'a> {
    #[serde(borrow)]
    elements: Vec<RawElement<'a>>,
}

#[derive(Deserialize)]
struct RawElement<'a> {
    #[serde(rename = "type")]
    kind: String,
    id: i64,
    #[serde(borrow, default)]
    lat: Option<&'a RawValue>,
    #[serde(borrow, default)]
    lon: Option<&'a RawValue>,
    #[serde(default)]
    nodes: Vec<i64>,
    #[serde(borrow, default)]
    geometry: Option<Vec<Option<RawPoint<'a>>>>,
    #[serde(borrow, default)]
    members: Vec<RawMember<'a>>,
    #[serde(default)]
    tags: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct RawPoint<'a> {
    #[serde(borrow)]
    lat: &'a RawValue,
    #[serde(borrow)]
    lon: &'a RawValue,
}

#[derive(Deserialize)]
struct RawMember<'a> {
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "ref")]
    id: i64,
    #[serde(default)]
    role: String,
    #[serde(borrow, default)]
    geometry: Option<Vec<Option<RawPoint<'a>>>>,
}

/// A coordinate in degrees, refused outside 90 degrees of latitude or 180 of longitude, which
/// also bounds every product the ring kernels form.
fn coord(lat: &RawValue, lon: &RawValue) -> Result<GeoCoord, String> {
    let (lat_e7, lon_e7) = (parse_decimal_e7(lat.get())?, parse_decimal_e7(lon.get())?);
    if lat_e7.abs() > 900_000_000 || lon_e7.abs() > 1_800_000_000 {
        return Err("out of range".to_owned());
    }
    Ok(GeoCoord { lat_e7, lon_e7 })
}

/// `out geom` points, `None` when any point is missing.
fn inline(points: &[Option<RawPoint>]) -> Result<Option<Vec<GeoCoord>>, String> {
    let mut out = Vec::with_capacity(points.len());
    for point in points {
        let Some(point) = point else { return Ok(None) };
        out.push(coord(point.lat, point.lon)?);
    }
    Ok(Some(out))
}

/// The ring without its closing point, or `None` when it does not close on three distinct points.
fn closed(mut points: Vec<GeoCoord>) -> Option<Vec<GeoCoord>> {
    (points.len() >= 4 && points.first() == points.last()).then(|| {
        points.pop();
        points
    })
}

/// Closed-way tags from the OSM wiki's area tag conventions: keys that make an area (except the
/// linear tags), and tags that make a line (`*` matches any value).
const AREA_KEYS: &str =
    "building building:part landuse natural leisure amenity water place shop tourism";
const LINEAR: &str =
    "highway=* barrier=* railway=* waterway=* power=line natural=coastline natural=tree_row";

/// Whether a closed way is an area: `area=yes` or `area=no` decide; else an area tag makes it an
/// area, a linear tag a line, and a way with neither is an area.
fn area_way(tags: &BTreeMap<String, String>) -> bool {
    let linear = |(k, v): (&String, &String)| {
        LINEAR
            .split(' ')
            .any(|t| t == format!("{k}=*") || t == format!("{k}={v}"))
    };
    let area = |(k, v)| AREA_KEYS.split(' ').any(|key| key == k) && !linear((k, v));
    match tags.get("area").map(String::as_str) {
        Some(answer @ ("yes" | "no")) => answer == "yes",
        _ => tags.iter().any(area) || !tags.iter().any(linear),
    }
}

/// Joins ways end to end into rings in ascending way ID, starting each ring from the lowest unused
/// way and taking the lowest unused way that continues it, reversed when needed. Unused ways are
/// indexed by their endpoints. Returns the closed rings and how many rings could not close.
fn assemble(ways: &BTreeMap<i64, Vec<GeoCoord>>) -> (Vec<Vec<GeoCoord>>, u32) {
    let mut ends: BTreeMap<GeoCoord, BTreeSet<i64>> = BTreeMap::new();
    let ends_of = |id: i64| [ways[&id].first(), ways[&id].last()].into_iter().flatten();
    for &id in ways.keys() {
        ends_of(id).for_each(|end| _ = ends.entry(*end).or_default().insert(id));
    }
    let mut used = BTreeSet::new();
    let take = |id: i64, ends: &mut BTreeMap<GeoCoord, BTreeSet<i64>>, used: &mut BTreeSet<i64>| {
        used.insert(id);
        ends_of(id).for_each(|end| _ = ends.get_mut(end).map(|ids| ids.remove(&id)));
    };
    let (mut rings, mut unclosed) = (Vec::new(), 0);
    for &first in ways.keys() {
        if used.contains(&first) {
            continue;
        }
        take(first, &mut ends, &mut used);
        let mut ring = ways[&first].clone();
        loop {
            if ring.len() >= 4 && ring.first() == ring.last() {
                ring.pop();
                rings.push(ring);
                break;
            }
            let end = ring.last().copied();
            let Some(next) = end.and_then(|end| ends.get(&end)?.first().copied()) else {
                unclosed += 1;
                break;
            };
            take(next, &mut ends, &mut used);
            let mut way = ways[&next].clone();
            if way.first().copied() != end {
                way.reverse();
            }
            ring.extend(way.into_iter().skip(1));
        }
    }
    (rings, unclosed)
}

fn xy(c: GeoCoord) -> (i128, i128) {
    (c.lon_e7.into(), c.lat_e7.into())
}

/// Twice the ring's signed area, in squared 1e-7 units.
fn doubled_area(ring: &[GeoCoord]) -> i128 {
    let edge = |i: usize| (xy(ring[i]), xy(ring[(i + 1) % ring.len()]));
    (0..ring.len())
        .map(edge)
        .map(|((ax, ay), (bx, by))| ax * by - bx * ay)
        .sum()
}

/// Whether `p` lies strictly inside `ring` (on the boundary is outside).
fn strictly_inside(ring: &[GeoCoord], p: GeoCoord) -> bool {
    let (px, py) = xy(p);
    let mut inside = false;
    for i in 0..ring.len() {
        let ((ax, ay), (bx, by)) = (xy(ring[i]), xy(ring[(i + 1) % ring.len()]));
        let cross = (bx - ax) * (py - ay) - (by - ay) * (px - ax);
        let within = ax.min(bx) <= px && px <= ax.max(bx) && ay.min(by) <= py && py <= ay.max(by);
        if cross == 0 && within {
            return false;
        }
        // An edge crossing the horizontal through `p` counts when the crossing is to its right.
        if (ay > py) != (by > py) && (cross > 0) == (by > ay) {
            inside = !inside;
        }
    }
    inside
}

/// The areas of a multipolygon: one per closed outer ring, each with the inner rings whose first
/// vertex the smallest containing outer strictly contains.
fn multipolygon(
    outer: Vec<Vec<GeoCoord>>,
    inner: Vec<Vec<GeoCoord>>,
    report: &mut ImportReport,
) -> Vec<GeoGeometry> {
    let mut holes: Vec<Vec<Vec<GeoCoord>>> = vec![Vec::new(); outer.len()];
    for ring in inner {
        let home = (0..outer.len())
            .filter(|&i| ring.first().is_some_and(|&p| strictly_inside(&outer[i], p)))
            .min_by_key(|&i| (doubled_area(&outer[i]).abs(), i));
        match home {
            Some(i) => holes[i].push(ring),
            None => report.skip("orphan_inner"),
        }
    }
    let areas = outer
        .into_iter()
        .zip(holes)
        .map(|(outer, holes)| GeoGeometry::Area { outer, holes });
    number_parts(areas.collect())
}

/// Parses Overpass JSON into features ordered by element kind (node, way, relation), then OSM ID,
/// then part. Untagged nodes and ways are geometry for others, not features.
pub fn parse_overpass(json: &str) -> Result<(Vec<GeoFeature>, ImportReport), ImportError> {
    let document: RawDocument =
        serde_json::from_str(json).map_err(|e| ImportError::new("overpass", e.to_string()))?;
    let error = |kind: &str, id: i64| {
        let context = format!("overpass {kind} {id}");
        move |message: String| ImportError::new(context.clone(), message)
    };
    let mut nodes = BTreeMap::new();
    let mut elements: BTreeMap<(u8, i64), &RawElement> = BTreeMap::new();
    for element in &document.elements {
        let unknown = || ImportError::new("overpass", format!("unknown type {}", element.kind));
        let rank = ["node", "way", "relation"]
            .iter()
            .position(|k| *k == element.kind);
        let rank = rank.ok_or_else(unknown)? as u8;
        if rank == 0 {
            let lat_lon = |m: String| error("node", element.id)(format!("lat and lon: {m}"));
            let (Some(lat), Some(lon)) = (element.lat, element.lon) else {
                return Err(lat_lon("missing".to_owned()));
            };
            nodes.insert(element.id, coord(lat, lon).map_err(lat_lon)?);
        }
        elements.insert((rank, element.id), element);
    }
    // A way's points: its `out geom` geometry, else its nodes from this file.
    let way_points = |way: &RawElement| match &way.geometry {
        Some(points) => inline(points),
        None => Ok(way.nodes.iter().map(|id| nodes.get(id).copied()).collect()),
    };
    let mut report = ImportReport::default();
    let (mut features, mut budget) = (Vec::new(), OutputBudget::new(json));
    for (&(rank, id), element) in &elements {
        let mut emit = |source: GeoSource, parts: Vec<GeoGeometry>| {
            for (geometry, part) in parts.into_iter().zip(0..) {
                let (source, properties) = (source.clone(), element.tags.clone());
                let feature = GeoFeature {
                    source,
                    part,
                    geometry,
                    properties,
                };
                budget.charge("overpass", &feature)?;
                features.push(feature);
            }
            Ok::<(), ImportError>(())
        };
        if element.tags.is_empty() {
            continue;
        }
        match rank {
            0 => emit(GeoSource::Node(id), vec![GeoGeometry::Point(nodes[&id])])?,
            1 => {
                let Some(points) = way_points(element).map_err(error("way", id))? else {
                    report.skip("missing_node");
                    continue;
                };
                let geometry = match closed(points.clone()).filter(|_| area_way(&element.tags)) {
                    Some(outer) => GeoGeometry::Area {
                        outer,
                        holes: Vec::new(),
                    },
                    None => GeoGeometry::Line(points),
                };
                emit(GeoSource::Way(id), vec![geometry])?;
            }
            _ => {
                if element.tags.get("type").map(String::as_str) != Some("multipolygon") {
                    report.skip("unsupported_relation");
                    continue;
                }
                let mut sides = [BTreeMap::new(), BTreeMap::new()];
                let mut missing = false;
                for member in element.members.iter().filter(|m| m.kind == "way") {
                    let way = elements.get(&(1, member.id)).copied();
                    let points = match (way, &member.geometry) {
                        (_, Some(points)) => inline(points).map_err(error("relation", id))?,
                        (Some(way), None) => way_points(way).map_err(error("relation", id))?,
                        (None, None) => None,
                    };
                    let Some(points) = points else {
                        missing = true;
                        break;
                    };
                    sides[usize::from(member.role == "inner")].insert(member.id, points);
                }
                if missing {
                    report.skip("missing_node");
                    continue;
                }
                let [(outer, open_outer), (inner, open_inner)] = sides.each_ref().map(assemble);
                (0..open_outer + open_inner).for_each(|_| report.skip("unclosed_ring"));
                emit(
                    GeoSource::Relation(id),
                    multipolygon(outer, inner, &mut report),
                )?;
            }
        }
    }
    Ok((features, report))
}
