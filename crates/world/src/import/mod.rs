//! Importers for Tiled JSON maps and LDtk projects.
//!
//! Importers are pure parsers: they read JSON from a string or a file and return engine types.
//! No simulation state is mutated and every collection is ordered, so the same file always gives
//! the same result.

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
