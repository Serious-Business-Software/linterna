//! Recipes: which rooms a level needs (contract rules 8 and 9).

use std::collections::BTreeMap;

use serde::Deserialize;

use super::RoomError;

/// The most rooms a level can have.
pub const MAX_NODES: u32 = 256;
/// The most cells a level may cover when a movement check runs.
pub const MAX_REACH_CELLS: u64 = 1 << 20;

/// An inclusive range of counts.
pub type Range = [u32; 2];

const fn one() -> Range {
    [1, 1]
}
const fn yes() -> bool {
    true
}
const fn one_u32() -> u32 {
    1
}
const fn default_bounds() -> [u32; 2] {
    [1024, 1024]
}
const fn default_attempts() -> u32 {
    64
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub version: u32,
    pub name: String,
    #[serde(default)]
    pub require_tags: Vec<String>,
    pub movement: Movement,
    pub main: Vec<Step>,
    #[serde(default)]
    pub corridors: Option<Corridors>,
    #[serde(default)]
    pub branches: Vec<Branch>,
    #[serde(default = "yes")]
    pub two_way: bool,
    #[serde(default)]
    pub require: Vec<Step>,
    #[serde(default = "default_bounds")]
    pub bounds: [u32; 2],
    #[serde(default = "default_attempts")]
    pub max_attempts: u32,
    #[serde(default)]
    pub tables: BTreeMap<String, Vec<TableEntry>>,
    #[serde(default)]
    pub decor: Vec<DecorPass>,
}

/// A tag and how many rooms of it: a main path step or a `require` check.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub tag: String,
    #[serde(default = "one")]
    pub count: Range,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Corridors {
    pub tag: String,
    pub chance: [u32; 2],
    #[serde(default = "one_u32")]
    pub max_run: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Branch {
    pub tag: String,
    #[serde(default = "one")]
    pub count: Range,
    pub from: Vec<String>,
    #[serde(default = "one")]
    pub depth: Range,
    #[serde(default)]
    pub filler: Option<String>,
    #[serde(default = "yes")]
    pub required: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableEntry {
    pub value: String,
    pub weight: u32,
}

/// How the player moves, for the traversability check (rules 20 to 23).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Movement {
    None,
    TopDown,
    Platformer(Platformer),
}

/// A platformer player one tile wide and `height` tall (rule 21).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Platformer {
    pub jump_height: u32,
    pub jump_distance: u32,
    #[serde(default)]
    pub dash: u32,
    #[serde(default)]
    pub wall_jump: bool,
    #[serde(default = "one_u32")]
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecorOn {
    Floor,
    Ceiling,
    Wall,
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecorMask {
    Blob,
    Edge,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "pass", rename_all = "snake_case", deny_unknown_fields)]
pub enum DecorPass {
    Scatter {
        layer: String,
        tiles: Vec<u16>,
        chance: [u32; 2],
        on: DecorOn,
    },
    Autotile {
        layer: String,
        mask: DecorMask,
        first: u16,
    },
}

fn range(field: &str, [lo, hi]: Range, min: u32, max: u32) -> Result<(), RoomError> {
    if lo < min || hi < lo || hi > max {
        return Err(RoomError::recipe(
            field,
            format!("[{lo}, {hi}] must be within {min} to {max}, low first"),
        ));
    }
    Ok(())
}

impl Recipe {
    /// Parses and checks a recipe (rule 8 and the template-free part of rule 9).
    pub fn from_json(json: &str) -> Result<Self, RoomError> {
        let recipe: Self =
            serde_json::from_str(json).map_err(|e| RoomError::recipe("", e.to_string()))?;
        recipe.check()?;
        Ok(recipe)
    }

    fn check(&self) -> Result<(), RoomError> {
        let fail = |field: &str, message: &str| Err(RoomError::recipe(field, message));
        if self.version != 1 {
            return fail("version", "must be 1");
        }
        // One step is a one-room level: the room is both the entrance and the exit.
        let last = self.main.len().wrapping_sub(1);
        if self.main.is_empty() {
            return fail("main", "needs at least one step");
        }
        let mut nodes = 0u64;
        for (i, step) in self.main.iter().enumerate() {
            let ends = i == 0 || i == last;
            let (min, max) = if ends { (1, 1) } else { (0, MAX_NODES) };
            range(&format!("main[{i}].count"), step.count, min, max)?;
            nodes += u64::from(step.count[1]);
        }
        if let Some(c) = &self.corridors {
            if c.chance[1] == 0 || c.chance[0] > c.chance[1] {
                return fail(
                    "corridors.chance",
                    "needs 0 <= chance[0] <= chance[1] and chance[1] >= 1",
                );
            }
            range("corridors.max_run", [1, c.max_run], 1, 8)?;
            nodes += (nodes - 1) * u64::from(c.max_run);
        }
        for (i, b) in self.branches.iter().enumerate() {
            let at = |f: &str| format!("branches[{i}].{f}");
            range(&at("count"), b.count, 0, MAX_NODES)?;
            range(&at("depth"), b.depth, 1, MAX_NODES)?;
            if b.from.is_empty() || b.from.len() > 32 {
                return fail(&at("from"), "lists 1 to 32 tags");
            }
            if b.depth[1] > 1 && b.filler.is_none() {
                return fail(&at("filler"), "is needed when depth can exceed 1");
            }
            nodes += u64::from(b.count[1]) * u64::from(b.depth[1]);
        }
        if nodes > u64::from(MAX_NODES) {
            return fail("main", "can make more than 256 rooms");
        }
        for (i, r) in self.require.iter().enumerate() {
            range(&format!("require[{i}].count"), r.count, 0, MAX_NODES)?;
        }
        range("max_attempts", [1, self.max_attempts], 1, 1000)?;
        let [w, h] = self.bounds;
        range("bounds", [w.min(h), w.max(h)], 1, 4096)?;
        if let Movement::Platformer(Platformer {
            jump_height,
            jump_distance,
            dash,
            height,
            ..
        }) = self.movement
        {
            range("movement.jump_height", [jump_height, jump_height], 1, 8)?;
            range(
                "movement.jump_distance",
                [jump_distance, jump_distance],
                1,
                16,
            )?;
            range("movement.dash", [dash, dash], 0, 8)?;
            range("movement.height", [height, height], 1, 4)?;
        }
        if self.movement != Movement::None && u64::from(w) * u64::from(h) > MAX_REACH_CELLS {
            return fail(
                "bounds",
                "may cover at most 2^20 cells when a movement check runs",
            );
        }
        if self.tables.len() > 256 {
            return fail("tables", "at most 256 tables");
        }
        for (name, entries) in &self.tables {
            if entries.is_empty()
                || entries.len() > 256
                || entries.iter().any(|e| !(1..=1000).contains(&e.weight))
            {
                return fail(
                    &format!("tables.{name}"),
                    "1 to 256 entries with weights 1 to 1000",
                );
            }
        }
        if self.decor.len() > 64 {
            return fail("decor", "at most 64 passes");
        }
        for (i, pass) in self.decor.iter().enumerate() {
            if let DecorPass::Scatter { tiles, chance, .. } = pass
                && (tiles.is_empty()
                    || tiles.len() > 256
                    || chance[1] == 0
                    || chance[0] > chance[1])
            {
                return fail(
                    &format!("decor[{i}]"),
                    "a scatter needs 1 to 256 tiles and a chance of at most 1",
                );
            }
        }
        Ok(())
    }
}
