//! Levels stitched from hand-made room templates (room generator contract,
//! `docs/superpowers/specs/2026-12-20-room-generator-contract.md`).
//!
//! Templates are Tiled maps with doors, objects and tags; a recipe says which rooms a level
//! needs. Everything is integer and ordered, so a seed, a recipe and a template set always give
//! the same level.

mod check;
mod decor;
mod generate;
mod graph;
mod place;
mod preview;
mod reach;
mod recipe;
mod report;
mod stitch;
mod template;
mod traverse;

pub use check::TemplateSet;
pub use decor::{DECOR_STREAM, HOOK_STREAM, decorate, generate_with};
pub use generate::{GenError, ROOMS_SALT, attempt, generate, sub_seed};
pub use graph::{GRAPH_STREAM, GraphNode, build_graph, draw_range, pick_weighted};
pub use place::{PLACE_STREAM, Placement, RoomLink, place_rooms};
pub use preview::{
    PREVIEW_DOOR, PREVIEW_EXIT, PREVIEW_LEDGE, PREVIEW_LOOT, PREVIEW_MARKER, PREVIEW_OPEN,
    PREVIEW_OUTLINE, PREVIEW_OUTSIDE, PREVIEW_SEAL, PREVIEW_SOLID, PREVIEW_SPAWN, PREVIEW_START,
};
pub use reach::{MAX_REACH_MOVES, Reach, ReachGrid};
pub use recipe::{
    Branch, Corridors, DecorMask, DecorOn, DecorPass, MAX_NODES, MAX_REACH_CELLS, Movement,
    Platformer, Range, Recipe, Step, TableEntry,
};
pub use report::{MAX_SWEEP_FAILURES, SweepReport, sweep};
pub use stitch::{
    Level, LevelStats, PlacedObject, PlacedRoom, TABLE_STREAM, VARIANT_STREAM, stitch,
};

pub use template::{
    Door, MAX_DOOR_WIDTH, MAX_TEMPLATE_SIDE, MIN_TEMPLATE_SIDE, ObjectKind, RoomTemplate, Side,
    TemplateLayer, TemplateObject,
};
pub use traverse::{check_level, check_spots, object_cell};

use std::fmt;

/// A template or recipe that breaks the contract, named by template id or recipe field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoomError {
    Template { id: String, message: String },
    Recipe { field: String, message: String },
}

impl RoomError {
    pub(crate) fn template(id: &str, message: impl Into<String>) -> Self {
        Self::Template {
            id: id.to_owned(),
            message: message.into(),
        }
    }

    pub(crate) fn recipe(field: &str, message: impl Into<String>) -> Self {
        Self::Recipe {
            field: field.to_owned(),
            message: message.into(),
        }
    }
}

impl fmt::Display for RoomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Template { id, message } => write!(f, "template {id:?}: {message}"),
            Self::Recipe { field, message } => write!(f, "recipe field {field}: {message}"),
        }
    }
}

impl std::error::Error for RoomError {}

/// Why one attempt failed; the next attempt retries with another sub-seed (rule 25).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Graph(String),
    Placement(String),
    Reach(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Graph(why) => write!(f, "graph: {why}"),
            Self::Placement(why) => write!(f, "placement: {why}"),
            Self::Reach(why) => write!(f, "reach: {why}"),
        }
    }
}
