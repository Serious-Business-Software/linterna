//! Importers for Tiled JSON maps and LDtk projects.
//!
//! Importers are pure parsers: they read JSON from a string or a file and return engine types.
//! No simulation state is mutated and every collection is ordered, so the same file always gives
//! the same result.

mod tiled;

pub use tiled::{TiledLayer, TiledMap, TiledTileset};

use std::collections::BTreeMap;
use std::fmt;

use fixed::Fx;
use serde::{Deserialize, Serialize};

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
