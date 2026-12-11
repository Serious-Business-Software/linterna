//! GeoJSON input (shapes and maps contract, fixed rule 9): exact decimal coordinates from raw JSON
//! number text, property values as strings, and one canonical feature order.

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
