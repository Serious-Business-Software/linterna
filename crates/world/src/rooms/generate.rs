//! Whole levels with retries (room generator contract, rules 10 and 25).

use super::{
    Failure, Level, RoomError, TemplateSet, build_graph, check_level, decorate, place_rooms, stitch,
};
use crate::rooms::Recipe;
use std::fmt;

/// The salt of attempt sub-seeds: `fixed::rand(seed, attempt, 0, ROOMS_SALT)` (rule 10).
pub const ROOMS_SALT: u32 = 0x524F_4F4D;

/// Why `generate` gave no level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenError {
    /// The recipe does not fit the template set; retrying cannot help (rule 9).
    Invalid(RoomError),
    /// Every attempt failed: how many of each kind, and the last failure (rule 25).
    NoLayout {
        seed: u32,
        attempts: u32,
        graph: u32,
        placement: u32,
        reach: u32,
        last: Failure,
    },
}

impl fmt::Display for GenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(e) => write!(f, "invalid: {e}"),
            Self::NoLayout {
                seed,
                attempts,
                graph,
                placement,
                reach,
                last,
            } => write!(
                f,
                "no layout for seed {seed} in {attempts} attempts \
                 ({graph} graph, {placement} placement, {reach} reach failures); last: {last}"
            ),
        }
    }
}

impl std::error::Error for GenError {}

/// The sub-seed of attempt `attempt` for `seed` (rule 10).
pub fn sub_seed(seed: u32, attempt: u32) -> u32 {
    fixed::rand(seed, attempt, 0, ROOMS_SALT)
}

/// One attempt: graph, placement, stitching, the traversability check and decoration.
pub fn attempt(
    templates: &TemplateSet,
    recipe: &Recipe,
    seed: u32,
    attempt: u32,
) -> Result<Level, Failure> {
    let sub = sub_seed(seed, attempt);
    let graph = build_graph(recipe, templates, sub)?;
    let (placed, links) = place_rooms(recipe, templates, &graph, sub)?;
    let mut level = stitch(
        recipe,
        templates,
        &graph,
        &placed,
        &links,
        [seed, attempt, sub],
    );
    check_level(&mut level, recipe.movement, recipe.two_way)?;
    fill_stats(&mut level, attempt + 1);
    decorate(&mut level, &recipe.decor);
    Ok(level)
}

/// Generates the level for `seed`: attempts `0, 1, ...` up to the recipe's `max_attempts`,
/// the first that succeeds being the level.
pub fn generate(templates: &TemplateSet, recipe: &Recipe, seed: u32) -> Result<Level, GenError> {
    recipe
        .check_templates(templates)
        .map_err(GenError::Invalid)?;
    let mut counts = [0u32; 3];
    let mut last = None;
    for k in 0..recipe.max_attempts {
        match attempt(templates, recipe, seed, k) {
            Ok(level) => return Ok(level),
            Err(failure) => {
                counts[match failure {
                    Failure::Graph(_) => 0,
                    Failure::Placement(_) => 1,
                    Failure::Reach(_) => 2,
                }] += 1;
                last = Some(failure);
            }
        }
    }
    Err(GenError::NoLayout {
        seed,
        attempts: recipe.max_attempts,
        graph: counts[0],
        placement: counts[1],
        reach: counts[2],
        last: last.expect("max_attempts is at least 1"),
    })
}

/// The graph statistics: room counts, main rooms, dead ends (rooms other than the entrance and
/// the exit with one link) and the deepest room.
fn fill_stats(level: &mut Level, attempts: u32) {
    let stats = &mut level.stats;
    stats.attempts = attempts;
    stats.rooms = level.rooms.len() as u32;
    for room in &level.rooms {
        *stats.rooms_by_tag.entry(room.tag.clone()).or_insert(0) += 1;
        stats.main_rooms += u32::from(room.main_path);
        stats.max_depth = stats.max_depth.max(room.depth);
        let children = level
            .rooms
            .iter()
            .filter(|c| c.parent == Some(room.node))
            .count();
        let exit = room.main_path && children == 0;
        stats.dead_ends += u32::from(room.parent.is_some() && children == 0 && !exit);
    }
}
