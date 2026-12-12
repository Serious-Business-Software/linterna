//! GeoJSON input (shapes and maps contract, fixed rule 9): exact decimal coordinates from raw JSON
//! number text, property values as strings, and one canonical feature order.

use super::ImportError;
use serde::Deserialize;
use serde_json::value::RawValue;
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// Two exact integers in 1e-7 of the input unit: degrees of latitude and longitude for Local,
/// northing and easting meters for Planar. Parsing accepts any value that fits `i64`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GeoCoord {
    pub lat_e7: i64,
    pub lon_e7: i64,
}

/// A feature's geometry. Area rings do not repeat their first point at the end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GeoGeometry {
    Point(GeoCoord),
    Line(Vec<GeoCoord>),
    Area {
        outer: Vec<GeoCoord>,
        holes: Vec<Vec<GeoCoord>>,
    },
}

/// A feature ID: an integer that fits `i64`, or text (any other JSON number ID is its raw text).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GeoKey {
    Int(i64),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GeoSource {
    Feature(Option<GeoKey>),
    Node(i64),
    Way(i64),
    Relation(i64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeoFeature {
    pub source: GeoSource,
    pub part: u32,
    pub geometry: GeoGeometry,
    pub properties: BTreeMap<String, String>,
}

/// Features matched per rule index and skipped per reason.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub matched: BTreeMap<u32, u32>,
    pub skipped: BTreeMap<String, u32>,
}

/// Reads a JSON decimal (`-12.5`, `3E-4`) exactly into units of 1e-7, rounding digits past the
/// seventh half to even. Exponents outside plus or minus 30 and values outside `i64` are errors.
pub fn parse_decimal_e7(text: &str) -> Result<i64, String> {
    let bad = || format!("not a decimal number: {text}");
    let (negative, body) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (mantissa, exponent) = match body.find(['e', 'E']) {
        Some(at) => {
            let exp = &body[at + 1..];
            let digits = exp.strip_prefix(['+', '-']).unwrap_or(exp);
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return Err(bad());
            }
            let trimmed = digits.trim_start_matches('0');
            let value: i64 = if trimmed.len() > 2 {
                31
            } else {
                trimmed.parse().unwrap_or(0)
            };
            if value > 30 {
                return Err(format!("exponent outside plus or minus 30: {text}"));
            }
            (
                &body[..at],
                if exp.starts_with('-') { -value } else { value },
            )
        }
        None => (body, 0),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits_ok = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || !digits_ok(whole) || !digits_ok(fraction) || mantissa.ends_with('.') {
        return Err(bad());
    }
    // `digits * 10^shift` in units of 1e-7.
    let digits: String = [whole, fraction].concat();
    let shift = exponent + 7 - fraction.len() as i64;
    let overflow = || format!("does not fit i64 in 1e-7 units: {text}");
    let (kept, dropped) = match shift {
        s if s >= 0 => (format!("{digits}{}", "0".repeat(s as usize)), String::new()),
        s => {
            let cut = digits.len().saturating_sub(s.unsigned_abs() as usize);
            let pad = (s.unsigned_abs() as usize).saturating_sub(digits.len());
            (
                digits[..cut].to_owned(),
                format!("{}{}", "0".repeat(pad), &digits[cut..]),
            )
        }
    };
    let kept = kept.trim_start_matches('0');
    if kept.len() > 19 {
        return Err(overflow());
    }
    let mut value: i128 = if kept.is_empty() {
        0
    } else {
        kept.parse().map_err(|_| overflow())?
    };
    let up = match dropped.bytes().next() {
        Some(b'5') if dropped.bytes().skip(1).all(|b| b == b'0') => value % 2 == 1,
        Some(first) => first >= b'5',
        None => false,
    };
    value += i128::from(up);
    let value = if negative { -value } else { value };
    i64::try_from(value).map_err(|_| overflow())
}

/// How much output one parse may emit per input byte: each emitted feature or part costs
/// `PART_COST`, each coordinate 16, and each property and text ID its bytes, so a feature copied
/// into many parts or relations, empty parts and huge keys cannot grow the output past 16 times
/// the input.
pub const MAX_OUTPUT_PER_INPUT_BYTE: u64 = 16;
/// The fixed cost of one emitted feature or part, more than 16 times an empty GeoJSON part (`[],`).
const PART_COST: u64 = 64;

/// The output a parse has left (see `MAX_OUTPUT_PER_INPUT_BYTE`).
pub(crate) struct OutputBudget(u64);

impl OutputBudget {
    pub(crate) fn new(input: &str) -> Self {
        Self((input.len() as u64).saturating_mul(MAX_OUTPUT_PER_INPUT_BYTE))
    }

    /// Charges one emitted feature, or fails once the output passes the cap.
    pub(crate) fn charge(
        &mut self,
        context: &str,
        feature: &GeoFeature,
    ) -> Result<(), ImportError> {
        let coords = match &feature.geometry {
            GeoGeometry::Point(_) => 1,
            GeoGeometry::Line(line) => line.len(),
            GeoGeometry::Area { outer, holes } => {
                outer.len() + holes.iter().map(Vec::len).sum::<usize>()
            }
        };
        let tags: usize = feature
            .properties
            .iter()
            .map(|(k, v)| k.len() + v.len())
            .sum();
        let key = match &feature.source {
            GeoSource::Feature(Some(GeoKey::Text(text))) => text.len(),
            _ => 0,
        };
        let cost = PART_COST + 16 * coords as u64 + (tags + key) as u64;
        self.0 = self.0.checked_sub(cost).ok_or_else(|| {
            ImportError::new(
                context,
                format!("output exceeds {MAX_OUTPUT_PER_INPUT_BYTE} times the input size"),
            )
        })?;
        Ok(())
    }
}

impl ImportReport {
    pub(crate) fn skip(&mut self, reason: &str) {
        *self.skipped.entry(reason.to_owned()).or_default() += 1;
    }
}

/// A property value as a string: strings as they are, other values as their raw JSON text with
/// whitespace outside strings removed.
fn property_text(raw: &RawValue) -> Result<String, String> {
    let text = raw.get();
    if text.starts_with('"') {
        return serde_json::from_str(text).map_err(|e| e.to_string());
    }
    let mut out = String::with_capacity(text.len());
    let (mut quoted, mut escaped) = (false, false);
    for c in text.chars() {
        match (quoted, escaped, c) {
            (true, true, _) => escaped = false,
            (true, false, '\\') => escaped = true,
            (_, _, '"') => quoted = !quoted,
            (false, _, c) if c.is_whitespace() => continue,
            _ => (),
        }
        out.push(c);
    }
    Ok(out)
}

fn feature_key(raw: &RawValue) -> Result<GeoKey, String> {
    let text = raw.get();
    if text.starts_with('"') {
        return serde_json::from_str(text)
            .map(GeoKey::Text)
            .map_err(|e| e.to_string());
    }
    if !text.starts_with(|c: char| c == '-' || c.is_ascii_digit()) {
        return Err(format!("id must be a string or number: {text}"));
    }
    Ok(text
        .parse()
        .map(GeoKey::Int)
        .unwrap_or_else(|_| GeoKey::Text(text.to_owned())))
}

#[derive(Deserialize)]
struct RawCollection<'a> {
    #[serde(rename = "type")]
    kind: String,
    #[serde(borrow)]
    features: Vec<RawFeature<'a>>,
}

#[derive(Deserialize)]
struct RawFeature<'a> {
    #[serde(borrow, default)]
    id: Option<&'a RawValue>,
    #[serde(borrow, default)]
    geometry: Option<RawGeometry<'a>>,
    #[serde(borrow, default)]
    properties: Option<BTreeMap<String, &'a RawValue>>,
}

#[derive(Deserialize)]
struct RawGeometry<'a> {
    #[serde(rename = "type")]
    kind: String,
    #[serde(borrow)]
    coordinates: Option<&'a RawValue>,
}

type Position<'a> = Vec<&'a RawValue>;

fn coord(position: &Position) -> Result<GeoCoord, String> {
    let [lon, lat, ..] = position.as_slice() else {
        return Err("a position needs longitude and latitude".to_owned());
    };
    Ok(GeoCoord {
        lat_e7: parse_decimal_e7(lat.get())?,
        lon_e7: parse_decimal_e7(lon.get())?,
    })
}

fn line(positions: &[Position]) -> Result<Vec<GeoCoord>, String> {
    positions.iter().map(coord).collect()
}

/// A GeoJSON ring without its closing point.
fn ring(positions: &[Position]) -> Result<Vec<GeoCoord>, String> {
    let mut ring = line(positions)?;
    if ring.len() > 1 && ring.first() == ring.last() {
        ring.pop();
    }
    Ok(ring)
}

fn area(rings: &[Vec<Position>]) -> Result<GeoGeometry, String> {
    let (outer, holes) = rings.split_first().ok_or("a polygon needs an outer ring")?;
    let holes = holes.iter().map(|h| ring(h)).collect::<Result<_, _>>()?;
    Ok(GeoGeometry::Area {
        outer: ring(outer)?,
        holes,
    })
}

/// The canonical words of a ring: rotated to start at its smallest `(lon, lat)` vertex.
fn ring_words(ring: &[GeoCoord], words: &mut Vec<i64>) {
    let start = (0..ring.len())
        .min_by_key(|&i| (ring[i].lon_e7, ring[i].lat_e7))
        .unwrap_or(0);
    words.push(ring.len() as i64);
    for c in ring[start..].iter().chain(&ring[..start]) {
        words.extend([c.lon_e7, c.lat_e7]);
    }
}

/// Canonical words of a geometry in 1e-7 units, compared in place of its bytes for ordering.
pub(crate) fn geometry_words(geometry: &GeoGeometry) -> Vec<i64> {
    let mut words = Vec::new();
    match geometry {
        GeoGeometry::Point(c) => words.extend([0, c.lon_e7, c.lat_e7]),
        GeoGeometry::Line(points) => {
            words.extend([1, points.len() as i64]);
            points
                .iter()
                .for_each(|c| words.extend([c.lon_e7, c.lat_e7]));
        }
        GeoGeometry::Area { outer, holes } => {
            words.push(2);
            ring_words(outer, &mut words);
            let mut sorted: Vec<Vec<i64>> = holes
                .iter()
                .map(|h| {
                    let mut w = Vec::new();
                    ring_words(h, &mut w);
                    w
                })
                .collect();
            sorted.sort_unstable_by(|a, b| a[1..].cmp(&b[1..]).then(a.len().cmp(&b.len())));
            words.push(sorted.len() as i64);
            sorted.into_iter().for_each(|w| words.extend(w));
        }
    }
    words
}

/// Numbers parts by their canonical first vertex (a line's first point, a ring's smallest vertex),
/// then by their whole canonical words.
pub(crate) fn number_parts(parts: Vec<GeoGeometry>) -> Vec<GeoGeometry> {
    let first = |words: &[i64]| match words.first() {
        Some(0) => words.get(1..3).map(<[i64]>::to_vec),
        _ => words.get(2..4).map(<[i64]>::to_vec),
    };
    let mut keyed: Vec<(Vec<i64>, GeoGeometry)> =
        parts.into_iter().map(|g| (geometry_words(&g), g)).collect();
    keyed.sort_by(|a, b| first(&a.0).cmp(&first(&b.0)).then_with(|| a.0.cmp(&b.0)));
    keyed.into_iter().map(|(_, g)| g).collect()
}

fn geometry(raw: &RawGeometry) -> Result<Option<Vec<GeoGeometry>>, String> {
    const KINDS: [&str; 6] = [
        "Point",
        "LineString",
        "Polygon",
        "MultiPoint",
        "MultiLineString",
        "MultiPolygon",
    ];
    if !KINDS.contains(&raw.kind.as_str()) {
        return Ok(None);
    }
    let coordinates = raw.coordinates.ok_or("missing coordinates")?.get();
    let parse = |e: serde_json::Error| e.to_string();
    Ok(Some(match raw.kind.as_str() {
        "Point" => vec![GeoGeometry::Point(coord(
            &serde_json::from_str(coordinates).map_err(parse)?,
        )?)],
        "LineString" => vec![GeoGeometry::Line(line(
            &serde_json::from_str::<Vec<Position>>(coordinates).map_err(parse)?,
        )?)],
        "Polygon" => vec![area(
            &serde_json::from_str::<Vec<Vec<Position>>>(coordinates).map_err(parse)?,
        )?],
        "MultiPoint" => {
            let points: Vec<Position> = serde_json::from_str(coordinates).map_err(parse)?;
            number_parts(
                points
                    .iter()
                    .map(|p| coord(p).map(GeoGeometry::Point))
                    .collect::<Result<_, _>>()?,
            )
        }
        "MultiLineString" => {
            let lines: Vec<Vec<Position>> = serde_json::from_str(coordinates).map_err(parse)?;
            number_parts(
                lines
                    .iter()
                    .map(|l| line(l).map(GeoGeometry::Line))
                    .collect::<Result<_, _>>()?,
            )
        }
        "MultiPolygon" => {
            let polygons: Vec<Vec<Vec<Position>>> =
                serde_json::from_str(coordinates).map_err(parse)?;
            number_parts(polygons.iter().map(|p| area(p)).collect::<Result<_, _>>()?)
        }
        _ => return Ok(None),
    }))
}

/// Parses a GeoJSON `FeatureCollection` into features in canonical order (fixed rule 9). A feature
/// with no geometry is skipped as `no_geometry`, and a `GeometryCollection` as `unsupported_geometry`.
pub fn parse_geojson(json: &str) -> Result<(Vec<GeoFeature>, ImportReport), ImportError> {
    let collection: RawCollection =
        serde_json::from_str(json).map_err(|e| ImportError::new("geojson", e.to_string()))?;
    if collection.kind != "FeatureCollection" {
        return Err(ImportError::new("geojson", "expected a FeatureCollection"));
    }
    let mut report = ImportReport::default();
    let mut sorted = Vec::new();
    for (index, raw) in collection.features.iter().enumerate() {
        let error = |field: String| {
            move |message: String| {
                ImportError::new(
                    format!("geojson feature {index}"),
                    format!("{field}: {message}"),
                )
            }
        };
        let key = raw
            .id
            .map(feature_key)
            .transpose()
            .map_err(error("id".to_owned()))?;
        let mut properties = BTreeMap::new();
        for (name, value) in raw.properties.iter().flatten() {
            properties.insert(
                name.clone(),
                property_text(value).map_err(error(format!("properties.{name}")))?,
            );
        }
        let Some(raw_geometry) = &raw.geometry else {
            report.skip("no_geometry");
            continue;
        };
        let Some(parts) = geometry(raw_geometry).map_err(error("geometry".to_owned()))? else {
            report.skip("unsupported_geometry");
            continue;
        };
        let words: Vec<i64> = parts.iter().flat_map(geometry_words).collect();
        sorted.push((key, words, properties, parts));
    }
    sorted.sort_by(|a, b| {
        compare_keys(&a.0, &b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    let (mut budget, mut features) = (OutputBudget::new(json), Vec::new());
    for (key, _, properties, parts) in sorted {
        for (geometry, part) in parts.into_iter().zip(0..) {
            let source = GeoSource::Feature(key.clone());
            let properties = properties.clone();
            let feature = GeoFeature {
                source,
                part,
                geometry,
                properties,
            };
            budget.charge("geojson", &feature)?;
            features.push(feature);
        }
    }
    Ok((features, report))
}

/// Features with an ID first (integers, then text), then features without one.
fn compare_keys(a: &Option<GeoKey>, b: &Option<GeoKey>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => a.cmp(b),
        (a, b) => b.is_some().cmp(&a.is_some()),
    }
}
