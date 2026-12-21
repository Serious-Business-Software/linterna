//! Importers for Tiled JSON maps (orthogonal, isometric, staggered isometric and hexagonal) and LDtk projects.
//!
//! Importers are pure parsers: they read JSON from a string or a file and return engine types.
//! No simulation state is mutated and every collection is ordered, so the same file always gives
//! the same result.

mod geo;
mod geo_clip;
mod geo_files;
mod geo_rules;
mod geo_tiles;
pub use geo_tiles::MAX_TILE_WORK;
mod ldtk;
mod overpass;
mod projection;
mod tiled;

pub use geo::{
    GeoCoord, GeoFeature, GeoGeometry, GeoKey, GeoSource, ImportReport, MAX_OUTPUT_PER_INPUT_BYTE,
    parse_decimal_e7, parse_geojson,
};

pub use geo_files::{
    GeoFormat, ImportFiles, import_map, load_shape_base, load_tile_base, projection_args,
};
pub use geo_rules::{GeoImport, GeoKind, GeoRule, GeoRules, build, build_with_tile_budget};
pub use ldtk::{
    LdtkEntity, LdtkEntityRef, LdtkFieldValue, LdtkIntGrid, LdtkLayer, LdtkLayerKind, LdtkLevel,
    LdtkNeighbour, LdtkPoint, LdtkProject,
};
pub use overpass::parse_overpass;
pub use projection::Projection;
pub use tiled::{
    TiledLayer, TiledMap, TiledObjectLayer, TiledOrientation, TiledTileset, TiledUnits,
};

use std::collections::BTreeMap;
use std::fmt;

use fixed::Fx;
use serde::{Deserialize, Serialize};

/// A point in an object polygon or polyline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapPoint {
    #[serde(with = "crate::serde_fx")]
    pub x: Fx,
    #[serde(with = "crate::serde_fx")]
    pub y: Fx,
}

/// The geometry of an imported object.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObjectShape {
    Rectangle,
    Point,
    Ellipse,
    Polygon(Vec<MapPoint>),
    Polyline(Vec<MapPoint>),
}

/// One object from a map or project, in tile or world units.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapObject {
    pub id: u32,
    pub name: String,
    pub class: String,
    pub layer: String,
    pub shape: ObjectShape,
    #[serde(with = "crate::serde_fx")]
    pub x: Fx,
    #[serde(with = "crate::serde_fx")]
    pub y: Fx,
    #[serde(with = "crate::serde_fx")]
    pub width: Fx,
    #[serde(with = "crate::serde_fx")]
    pub height: Fx,
    #[serde(with = "crate::serde_fx")]
    pub rotation: Fx,
    pub properties: PropertyMap,
}

/// A custom property value from either map format.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PropertyValue {
    Bool(bool),
    Int(i64),
    Float(#[serde(with = "crate::serde_fx")] Fx),
    String(String),
    Color(String),
    File(String),
    Object(u32),
    Class(String),
}

/// Custom properties keyed by name.
pub type PropertyMap = BTreeMap<String, PropertyValue>;

/// Which Tiled high-bit transform flags a tile carries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TileTransform {
    pub flip_x: bool,
    pub flip_y: bool,
    pub diagonal: bool,
}

impl TileTransform {
    /// No flip or rotation.
    pub const NONE: Self = Self {
        flip_x: false,
        flip_y: false,
        diagonal: false,
    };

    /// Splits a Tiled global tile ID into its base gid and transform flags.
    ///
    /// Tiled's three high bits are horizontal flip (`0x80000000`), vertical flip
    /// (`0x40000000`) and the diagonal flip that also expresses quarter turns
    /// (`0x20000000`).
    pub fn from_gid(gid: u32) -> (u32, Self) {
        (
            gid & 0x1fff_ffff,
            Self {
                flip_x: gid & 0x8000_0000 != 0,
                flip_y: gid & 0x4000_0000 != 0,
                diagonal: gid & 0x2000_0000 != 0,
            },
        )
    }

    /// The number of clockwise quarter turns in Tiled's flag combination.
    ///
    /// Tiled applies the diagonal flip first, then the horizontal and vertical flips. Only four
    /// combinations are pure rotations: identity (0), horizontal plus vertical (2), diagonal
    /// plus vertical (1) and diagonal plus horizontal (3). The other four are reflections, so
    /// this returns 0 for them and the flip flags carry the reflection.
    pub fn rotation_quarters(self) -> u8 {
        match (self.diagonal, self.flip_x, self.flip_y) {
            (false, true, true) => 2,
            (true, false, true) => 1,
            (true, true, false) => 3,
            _ => 0,
        }
    }
}

impl fmt::Display for TileTransform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "flip_x={} flip_y={} diagonal={}",
            self.flip_x, self.flip_y, self.diagonal
        )
    }
}

/// An import error that names the file, map, layer or object that failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportError {
    context: String,
    message: String,
}

impl ImportError {
    pub fn new(context: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            context: context.into(),
            message: message.into(),
        }
    }

    pub fn context(&self) -> &str {
        &self.context
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.context, self.message)
    }
}

impl std::error::Error for ImportError {}

pub(crate) fn parse_value(kind: &str, value: &serde_json::Value) -> Result<PropertyValue, String> {
    match kind {
        "" | "string" => value
            .as_str()
            .map(|s| PropertyValue::String(s.to_owned()))
            .ok_or_else(|| "expected a string value".to_owned()),
        "bool" => value
            .as_bool()
            .map(PropertyValue::Bool)
            .ok_or_else(|| "expected a bool value".to_owned()),
        "int" => value
            .as_i64()
            .map(PropertyValue::Int)
            .ok_or_else(|| "expected an integer value".to_owned()),
        "float" => {
            if value.is_number() {
                Fx::parse(&value.to_string())
                    .map(PropertyValue::Float)
                    .map_err(|error| format!("bad float: {error}"))
            } else {
                Err("expected a numeric value".to_owned())
            }
        }
        "color" => value
            .as_str()
            .map(|s| PropertyValue::Color(s.to_owned()))
            .ok_or_else(|| "expected a colour string".to_owned()),
        "file" => value
            .as_str()
            .map(|s| PropertyValue::File(s.to_owned()))
            .ok_or_else(|| "expected a file string".to_owned()),
        "object" => value
            .as_u64()
            .and_then(|id| u32::try_from(id).ok())
            .map(PropertyValue::Object)
            .ok_or_else(|| "expected an object id".to_owned()),
        "class" => value
            .as_str()
            .map(|s| PropertyValue::Class(s.to_owned()))
            .ok_or_else(|| "expected a class name".to_owned()),
        other => Err(format!("unsupported property type {other:?}")),
    }
}
