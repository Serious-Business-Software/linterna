//! The scenario file format: parsing, validation and the resolved fixed-point form.

use fixed::{Fx, Vec2Fx, WorldPos};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt;

fn default_tick_rate() -> u32 {
    60
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub name: String,
    pub seed: u32,
    #[serde(default = "default_tick_rate")]
    pub tick_rate: u32,
    pub ticks: u32,
    pub arena: Arena,
    pub capacity: u32,
    pub spawn: Spawn,
    pub enemy: EnemyParams,
    pub player: PlayerParams,
    pub script: Vec<ScriptSegment>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Arena {
    pub origin_chunk: [i32; 2],
    pub size_chunks: [u32; 2],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Spawn {
    Uniform,
    NearPlayer { radius: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EnemyParams {
    pub radius: String,
    pub max_speed: String,
    pub accel: String,
    pub separation: String,
    pub max_neighbors: u32,
    pub health: i32,
    pub respawn_delay: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlayerParams {
    pub start: [String; 2],
    pub radius: String,
    pub speed: String,
    pub aura_radius: String,
    pub aura_damage: i32,
    pub contact_damage: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScriptSegment {
    pub ticks: u32,
    pub r#move: [i8; 2],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioError {
    pub path: String,
    pub message: String,
}

impl std::error::Error for ScenarioError {}

impl fmt::Display for ScenarioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.message)
    }
}

fn err<T>(path: &str, message: impl Into<String>) -> Result<T, ScenarioError> {
    Err(ScenarioError {
        path: path.to_string(),
        message: message.into(),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResolvedSpawn {
    Uniform,
    NearPlayer { radius: Fx },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedEnemy {
    pub radius: Fx,
    pub max_speed: Fx,
    pub accel: Fx,
    pub separation: Fx,
    pub max_neighbors: u32,
    pub health: i32,
    pub respawn_delay: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedPlayer {
    pub start: WorldPos,
    pub radius: Fx,
    pub speed: Fx,
    pub aura_radius: Fx,
    pub aura_damage: i32,
    pub contact_damage: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub seed: u32,
    pub tick_rate: u32,
    pub ticks: u32,
    pub arena: Arena,
    pub capacity: u32,
    pub spawn: ResolvedSpawn,
    pub enemy: ResolvedEnemy,
    pub player: ResolvedPlayer,
    pub script: Vec<ScriptSegment>,
}

impl Resolved {
    pub fn arena_min(&self) -> WorldPos {
        WorldPos {
            chunk: self.arena.origin_chunk,
            local: [Fx::ZERO; 2],
        }
    }

    pub fn arena_max(&self) -> WorldPos {
        let o = self.arena.origin_chunk;
        let s = self.arena.size_chunks;
        WorldPos {
            chunk: [
                o[0].wrapping_add(s[0] as i32),
                o[1].wrapping_add(s[1] as i32),
            ],
            local: [Fx::ZERO; 2],
        }
    }

    pub fn contains(&self, p: WorldPos) -> bool {
        let (lo, hi) = (self.arena_min(), self.arena_max());
        (0..2).all(|i| {
            let k = (p.chunk[i], p.local[i].0);
            k >= (lo.chunk[i], lo.local[i].0) && k < (hi.chunk[i], hi.local[i].0)
        })
    }

    pub fn clamp_to_arena(&self, p: WorldPos) -> WorldPos {
        let (lo, hi) = (self.arena_min(), self.arena_max());
        let mut out = p;
        for i in 0..2 {
            let k = (p.chunk[i], p.local[i].0);
            let max = (hi.chunk[i] - 1, fixed::CHUNK_MASK);
            let k = k.max((lo.chunk[i], lo.local[i].0)).min(max);
            out.chunk[i] = k.0;
            out.local[i] = Fx(k.1);
        }
        out
    }
}

pub fn load_scenario(json: &str) -> Result<Scenario, ScenarioError> {
    serde_json::from_str(json).map_err(|e| ScenarioError {
        path: "$".to_string(),
        message: format!("{} (line {}, column {})", e, e.line(), e.column()),
    })
}

pub fn scenario_schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(Scenario)).unwrap_or(serde_json::Value::Null)
}

fn in_range(path: &str, v: u32, lo: u32, hi: u32) -> Result<(), ScenarioError> {
    if v < lo || v > hi {
        return err(path, format!("{v} is outside {lo} to {hi}"));
    }
    Ok(())
}

fn fx(path: &str, s: &str) -> Result<Fx, ScenarioError> {
    Fx::parse(s).or_else(|e| err(path, format!("{s:?} is not a decimal: {e}")))
}

fn positive(path: &str, s: &str) -> Result<Fx, ScenarioError> {
    let v = fx(path, s)?;
    if v.0 <= 0 || v.0 > Fx::from_int(64).0 {
        return err(path, format!("{s:?} must be above 0 and at most 64"));
    }
    Ok(v)
}

impl Scenario {
    pub fn input_at(&self, tick: u32) -> [i8; 2] {
        let total: u64 = self.script.iter().map(|s| u64::from(s.ticks)).sum();
        if total == 0 {
            return [0, 0];
        }
        let mut t = u64::from(tick) % total;
        for seg in &self.script {
            if t < u64::from(seg.ticks) {
                return seg.r#move;
            }
            t -= u64::from(seg.ticks);
        }
        [0, 0]
    }

    pub fn validate(&self) -> Result<Resolved, ScenarioError> {
        in_range("tick_rate", self.tick_rate, 1, 240)?;
        in_range("ticks", self.ticks, 1, u32::MAX)?;
        in_range("capacity", self.capacity, 1, 16_777_216)?;
        for i in 0..2 {
            in_range("arena.size_chunks", self.arena.size_chunks[i], 1, 64)?;
            if self.arena.origin_chunk[i]
                .checked_add(self.arena.size_chunks[i] as i32)
                .is_none()
            {
                return err("arena.origin_chunk", "origin plus size overflows");
            }
        }
        let e = &self.enemy;
        in_range("enemy.max_neighbors", e.max_neighbors, 1, 64)?;
        let max_speed = positive("enemy.max_speed", &e.max_speed)?;
        let enemy = ResolvedEnemy {
            radius: positive("enemy.radius", &e.radius)?,
            max_speed,
            accel: fx("enemy.accel", &e.accel)?,
            separation: fx("enemy.separation", &e.separation)?,
            max_neighbors: e.max_neighbors,
            health: e.health,
            respawn_delay: e.respawn_delay,
        };
        let spawn = match &self.spawn {
            Spawn::Uniform => ResolvedSpawn::Uniform,
            Spawn::NearPlayer { radius: r } => ResolvedSpawn::NearPlayer {
                radius: positive("spawn.radius", r)?,
            },
        };
        if self.script.is_empty() {
            return err("script", "must not be empty");
        }
        for (i, seg) in self.script.iter().enumerate() {
            in_range(&format!("script[{i}].ticks"), seg.ticks, 1, u32::MAX)?;
            if seg.r#move.iter().any(|m| !(-1..=1).contains(m)) {
                return err(
                    &format!("script[{i}].move"),
                    "components must be -1, 0 or 1",
                );
            }
        }
        let p = &self.player;
        let mut resolved = Resolved {
            seed: self.seed,
            tick_rate: self.tick_rate,
            ticks: self.ticks,
            arena: self.arena.clone(),
            capacity: self.capacity,
            spawn,
            enemy,
            player: ResolvedPlayer {
                start: WorldPos::default(),
                radius: positive("player.radius", &p.radius)?,
                speed: positive("player.speed", &p.speed)?,
                aura_radius: positive("player.aura_radius", &p.aura_radius)?,
                aura_damage: p.aura_damage,
                contact_damage: p.contact_damage,
            },
            script: self.script.clone(),
        };
        let sx = fx("player.start", &p.start[0])?;
        let sy = fx("player.start", &p.start[1])?;
        let start = resolved.arena_min().offset(Vec2Fx::new(sx, sy));
        if !resolved.contains(start) {
            return err("player.start", "is outside the arena");
        }
        resolved.player.start = start;
        Ok(resolved)
    }
}
