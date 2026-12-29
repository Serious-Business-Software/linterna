//! Deterministic fixed-point particles for games that keep their effects in the simulation.

use crate::prelude::*;
use alloc::borrow::Borrow;

use fixed::{Fx, Vec2Fx, WorldPos, rand, rand_below};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{Color, ConfigError, DrawItem, DrawList, FillShape, Rgba, SpriteId, StateHasher};

const STREAM_LIFETIME: u32 = 0;
const STREAM_SPEED: u32 = 1;
const STREAM_DIRECTION: u32 = 2;
const STREAM_STRIDE: u32 = 20;

/// The most particles one emitter may hold (`EmitterConfig::cap`), so a config or a save cannot ask for an
/// unbounded slot array.
pub const MAX_PARTICLES: u32 = 65_536;

/// One live particle. The slot index is the stable draw id component.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Particle {
    #[serde(with = "crate::serde_pos")]
    pub position: WorldPos,
    #[serde(with = "crate::serde_fx::vec2")]
    pub velocity: Vec2Fx,
    /// Ticks lived so far, zero on the tick it spawned.
    pub age: u32,
    /// Ticks it stays alive; it is removed once `age` reaches this.
    pub lifetime: u32,
    /// Start and end size in world units, sampled by age in [`Emitter::draw`].
    #[serde(with = "fx_pair")]
    pub size: [Fx; 2],
}

/// `[Fx; 2]` as two raw `i32`s.
mod fx_pair {
    use fixed::Fx;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(v: &[Fx; 2], s: S) -> Result<S::Ok, S::Error> {
        v.map(Fx::raw).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[Fx; 2], D::Error> {
        Ok(<[i32; 2]>::deserialize(d)?.map(Fx))
    }
}

/// What an [`Emitter`] saves: everything but the parameters, which are parsed again from the config.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedEmitter {
    #[serde(with = "crate::serde_pos")]
    position: WorldPos,
    config: EmitterConfig,
    slots: Vec<Option<Particle>>,
    spawn_credit: i64,
    burst_pending: u32,
    continuous: bool,
}

/// How a particle emitter spawns, moves and draws particles.
///
/// Fixed-point values use the usual decimal strings (`"0.25"` is a quarter).
/// Colours and sprites are presentation only and are not part of [`Emitter::hash`].
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct EmitterConfig {
    /// Particles spawned per tick, as a fraction; `"0.25"` spawns one every four ticks.
    pub spawn_rate: String,
    /// Inclusive `[minimum, maximum]` lifetime in ticks.
    pub lifetime: [u32; 2],
    /// Inclusive `[minimum, maximum]` initial speed in world units per tick.
    pub speed: [String; 2],
    /// The direction most particles travel in before `spread` is applied.
    pub direction: [String; 2],
    /// Radius of the random direction offset added to `direction`, in unit vectors.
    pub spread: String,
    /// Velocity added every tick, in world units per tick squared.
    pub gravity: [String; 2],
    /// Velocity multiplier applied every tick, from zero through one.
    pub drag: String,
    /// `[start, end]` size in world units across the lifetime.
    pub size: [String; 2],
    /// Colour stops sampled across the lifetime. At least one is required.
    pub colors: Vec<Color>,
    /// `true` blends each particle's colour smoothly between the two neighbouring stops (integer arithmetic on the
    /// sRGB bytes and alpha, age 0 the first stop and the last age the last stop); `false`, the default, steps from
    /// one stop to the next. Written only when `true`.
    #[serde(skip_serializing_if = "core::ops::Not::not")]
    pub smooth_colors: bool,
    /// Maximum live particles. New particles are dropped when every slot is full.
    pub cap: u32,
    /// Ticks each sprite frame lasts when a sprite is configured.
    pub sprite_ticks: u32,
    /// An atlas sprite named by the game after config parsing; `None` draws `shape`.
    #[serde(skip)]
    #[schemars(skip)]
    pub sprite: Option<SpriteId>,
    /// The draw layer, ordered with sprites, text and fills (lowest first).
    pub layer: i8,
    /// What a particle without a sprite looks like.
    pub shape: ParticleShape,
    /// One art pixel in world units, such as `"0.0625"` for sixteen to a tile. Above zero, square particles snap
    /// their size and edges to this grid so they match pixel art; `"0"` leaves them smooth.
    pub pixel: String,
}

/// The look of a particle drawn without a sprite.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ParticleShape {
    /// A smooth disc.
    #[default]
    Circle,
    /// A solid square, snapped to `pixel` when that is set.
    Square,
}

impl Default for EmitterConfig {
    fn default() -> EmitterConfig {
        let text = |value: &str| value.to_string();
        EmitterConfig {
            spawn_rate: text("0.25"),
            lifetime: [30, 60],
            speed: [text("1"), text("3")],
            direction: [text("0"), text("-1")],
            spread: text("1"),
            gravity: [text("0"), text("0.05")],
            drag: text("0.98"),
            size: [text("0.25"), text("0")],
            colors: vec![Color::Yellow, Color::Orange, Color::Red],
            smooth_colors: false,
            cap: 256,
            sprite_ticks: 1,
            sprite: None,
            layer: 0,
            shape: ParticleShape::Circle,
            pixel: text("0"),
        }
    }
}

impl EmitterConfig {
    /// A hit's sparks: a quick radial burst of warm dots, for `Emitter::burst`. Place the emitter at the contact.
    pub fn hit_sparks() -> Self {
        let text = |s: &str| s.to_string();
        EmitterConfig {
            spawn_rate: text("0"),
            lifetime: [10, 24],
            speed: [text("0.06"), text("0.2")],
            direction: [text("0"), text("1")],
            spread: text("6"),
            gravity: [text("0"), text("0")],
            drag: text("0.86"),
            size: [text("0.16"), text("0")],
            colors: vec![Color::White, Color::Yellow, Color::Orange],
            cap: 96,
            layer: 4,
            ..EmitterConfig::default()
        }
    }

    /// Parses and checks every fixed-point range. Drawing fields are checked too.
    pub fn validate(&self) -> Result<(), ConfigError> {
        self.params().map(|_| ())
    }

    fn params(&self) -> Result<Params, ConfigError> {
        let spawn_rate = parse_fx("spawn_rate", &self.spawn_rate)?;
        if spawn_rate.0 < 0 {
            return Err(invalid("spawn_rate", "must not be negative"));
        }
        if self.lifetime[0] == 0 || self.lifetime[1] < self.lifetime[0] {
            return Err(invalid(
                "lifetime",
                "must be two positive ticks with the minimum no larger than the maximum",
            ));
        }
        let speed = nonnegative_range("speed", parse_pair("speed", &self.speed)?)?;
        let direction = parse_pair("direction", &self.direction)?;
        let direction = Vec2Fx::new(direction[0], direction[1]);
        if direction == Vec2Fx::ZERO {
            return Err(invalid("direction", "must not be zero"));
        }
        let direction = direction.normalize_or_zero();
        let spread = parse_fx("spread", &self.spread)?;
        if spread.0 < 0 {
            return Err(invalid("spread", "must not be negative"));
        }
        let gravity = parse_pair("gravity", &self.gravity)?;
        let gravity = Vec2Fx::new(gravity[0], gravity[1]);
        let drag = parse_fx("drag", &self.drag)?;
        if !(0..=Fx::ONE.raw()).contains(&drag.0) {
            return Err(invalid("drag", "must be from 0 through 1"));
        }
        let size = nonnegative_pair("size", parse_pair("size", &self.size)?)?;
        if self.colors.is_empty() {
            return Err(invalid("colors", "needs at least one colour stop"));
        }
        if self.cap == 0 || self.cap > MAX_PARTICLES {
            return Err(invalid(
                "cap",
                format!("must be from 1 through {MAX_PARTICLES}"),
            ));
        }
        if self.sprite_ticks == 0 {
            return Err(invalid("sprite_ticks", "must be at least 1"));
        }
        let pixel = parse_fx("pixel", &self.pixel)?;
        if pixel.0 < 0 {
            return Err(invalid("pixel", "must not be negative"));
        }
        Ok(Params {
            spawn_rate,
            lifetime: self.lifetime,
            speed,
            direction,
            spread,
            gravity,
            drag,
            size,
            colors: self.colors.clone(),
            smooth_colors: self.smooth_colors,
            cap: self.cap,
            sprite_ticks: self.sprite_ticks,
            sprite: self.sprite,
            layer: self.layer,
            shape: self.shape,
            pixel,
        })
    }
}

pub(crate) fn invalid(field: &str, problem: impl ToString) -> ConfigError {
    ConfigError::Invalid {
        field: field.into(),
        problem: problem.to_string(),
    }
}

pub(crate) fn parse_fx(field: &str, text: &str) -> Result<Fx, ConfigError> {
    Fx::parse(text).map_err(|error| invalid(field, error))
}

pub(crate) fn parse_pair(field: &str, values: &[String; 2]) -> Result<[Fx; 2], ConfigError> {
    Ok([parse_fx(field, &values[0])?, parse_fx(field, &values[1])?])
}

pub(crate) fn nonnegative_range(field: &str, range: [Fx; 2]) -> Result<[Fx; 2], ConfigError> {
    if range[0].0 < 0 || range[1].0 < range[0].0 {
        return Err(invalid(
            field,
            "must be nonnegative with the minimum no larger than the maximum",
        ));
    }
    Ok(range)
}

fn nonnegative_pair(field: &str, pair: [Fx; 2]) -> Result<[Fx; 2], ConfigError> {
    if pair[0].0 < 0 || pair[1].0 < 0 {
        return Err(invalid(field, "must not be negative"));
    }
    Ok(pair)
}

#[derive(Clone, Debug)]
struct Params {
    spawn_rate: Fx,
    lifetime: [u32; 2],
    speed: [Fx; 2],
    direction: Vec2Fx,
    spread: Fx,
    gravity: Vec2Fx,
    drag: Fx,
    size: [Fx; 2],
    colors: Vec<Color>,
    smooth_colors: bool,
    cap: u32,
    sprite_ticks: u32,
    sprite: Option<SpriteId>,
    layer: i8,
    shape: ParticleShape,
    pixel: Fx,
}

/// A fixed-slot particle source. Slots are stable, so draw ids are `id_base + slot`.
///
/// Each tick advances every live particle, then emits queued bursts and the continuous
/// spawn credit. A full emitter drops new particles and says so through [`Emitter::is_idle`]
/// never becoming false for the dropped extras. Construction allocates the slot array once;
/// ticking and drawing do not allocate.
#[derive(Clone, Debug)]
pub struct Emitter {
    /// The spawn point for new particles. Movable while live particles keep their old path.
    pub position: WorldPos,
    config: EmitterConfig,
    params: Params,
    slots: Box<[Option<Particle>]>,
    live: usize,
    spawn_credit: i64,
    burst_pending: u32,
    continuous: bool,
}

/// Saves the position, config, every slot, the spawn credit, queued bursts and whether it emits continuously, so
/// a restored emitter hashes and plays on exactly as the saved one. The config's sprite is not saved; set it again
/// with [`Emitter::set_sprite`].
impl Serialize for Emitter {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        SavedEmitter {
            position: self.position,
            config: self.config.clone(),
            slots: self.slots.to_vec(),
            spawn_credit: self.spawn_credit,
            burst_pending: self.burst_pending,
            continuous: self.continuous,
        }
        .serialize(s)
    }
}

/// Checks the config as [`Emitter::new`] does and that there is one slot per particle of its cap.
impl<'de> Deserialize<'de> for Emitter {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Emitter, D::Error> {
        use serde::de::Error;
        let saved = SavedEmitter::deserialize(d)?;
        // Check the config and the slot count before anything is allocated from them.
        let params = saved.config.params().map_err(D::Error::custom)?;
        if saved.slots.len() != params.cap as usize {
            return Err(D::Error::custom("slots: one per particle of the cap"));
        }
        let mut emitter = Emitter::from_parts(
            saved.config,
            params,
            saved.position,
            saved.slots.into_boxed_slice(),
        );
        emitter.spawn_credit = saved.spawn_credit;
        emitter.burst_pending = saved.burst_pending;
        emitter.continuous = saved.continuous;
        Ok(emitter)
    }
}

impl Emitter {
    /// Sets the sprite particles draw with (`None` draws the config's shape), such as after restoring a save.
    pub fn set_sprite(&mut self, sprite: Option<SpriteId>) {
        self.config.sprite = sprite;
        self.params.sprite = sprite;
    }

    /// Validates `config` and allocates its fixed slot array. Continuous emission starts
    /// enabled when the configured spawn rate is positive.
    pub fn new<C: Borrow<EmitterConfig>>(
        config: C,
        position: WorldPos,
    ) -> Result<Emitter, ConfigError> {
        let config = config.borrow().clone();
        let params = config.params()?;
        let slots = vec![None; params.cap as usize].into_boxed_slice();
        Ok(Emitter::from_parts(config, params, position, slots))
    }

    /// An emitter over checked parameters and a slot array of `params.cap` slots, counting the live ones.
    fn from_parts(
        config: EmitterConfig,
        params: Params,
        position: WorldPos,
        slots: Box<[Option<Particle>]>,
    ) -> Emitter {
        let continuous = params.spawn_rate > Fx::ZERO;
        Emitter {
            position: position.rebase(),
            config,
            params,
            live: slots.iter().flatten().count(),
            slots,
            spawn_credit: 0,
            burst_pending: 0,
            continuous,
        }
    }

    /// The config this emitter was built from.
    pub fn config(&self) -> &EmitterConfig {
        &self.config
    }

    pub fn position(&self) -> WorldPos {
        self.position
    }

    pub fn set_position(&mut self, position: WorldPos) {
        self.position = position.rebase();
    }

    /// Queues `count` particles for the next [`Emitter::tick`].
    pub fn burst(&mut self, count: u32) {
        self.burst_pending = self.burst_pending.saturating_add(count);
    }

    /// Turns continuous spawning on or off. The exact fractional credit is kept.
    pub fn set_continuous(&mut self, on: bool) {
        self.continuous = on;
    }

    pub fn emit_continuously(&mut self, on: bool) {
        self.set_continuous(on);
    }

    pub fn continuous(&self) -> bool {
        self.continuous
    }

    pub fn is_emitting(&self) -> bool {
        self.continuous && self.params.spawn_rate > Fx::ZERO
    }

    /// Advances every live particle, expires old ones, then emits new ones.
    pub fn tick(&mut self, seed: u32, tick: u32, id: u32) {
        self.advance();

        let mut to_spawn = self.burst_pending;
        self.burst_pending = 0;
        if self.continuous {
            self.spawn_credit += i64::from(self.params.spawn_rate.0);
            let whole = self.spawn_credit >> 16;
            if whole > 0 {
                self.spawn_credit -= whole << 16;
                to_spawn = to_spawn.saturating_add(whole.min(i64::from(u32::MAX)) as u32);
            }
        }

        // Visit each free slot once, still in draw-ID and random-stream order.
        let count = (to_spawn as usize).min(self.slots.len() - self.live);
        for (slot, entry) in self
            .slots
            .iter_mut()
            .enumerate()
            .filter(|(_, p)| p.is_none())
            .take(count)
        {
            *entry = Some(spawn(
                &self.params,
                self.position,
                seed,
                tick,
                id,
                slot as u32,
            ));
            self.live += 1;
        }
    }

    /// True when nothing is alive, no burst is queued and continuous emission cannot add more.
    pub fn is_idle(&self) -> bool {
        self.live == 0 && self.burst_pending == 0 && !self.is_emitting()
    }

    pub fn len(&self) -> usize {
        self.live
    }

    pub fn live(&self) -> usize {
        self.live
    }

    pub fn count(&self) -> usize {
        self.live
    }

    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    /// The particle in `slot`, alive or not, for inspection and tests.
    pub fn particle(&self, slot: u32) -> Option<&Particle> {
        self.slots.get(slot as usize)?.as_ref()
    }

    /// Every live particle paired with its stable slot index.
    pub fn particles(&self) -> impl Iterator<Item = (u32, &Particle)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(slot, particle)| {
                particle.as_ref().map(|particle| (slot as u32, particle))
            })
    }

    pub fn slots(&self) -> &[Option<Particle>] {
        &self.slots
    }

    /// Folds the simulation-relevant config and every live slot into the game state hash.
    #[allow(clippy::should_implement_trait)]
    pub fn hash(&self, h: &mut StateHasher) {
        let p = &self.params;
        h.write_fx(p.spawn_rate);
        for v in p.lifetime {
            h.write_u32(v);
        }
        for v in p.speed {
            h.write_fx(v);
        }
        h.write_fx(p.direction.x);
        h.write_fx(p.direction.y);
        h.write_fx(p.spread);
        h.write_fx(p.gravity.x);
        h.write_fx(p.gravity.y);
        h.write_fx(p.drag);
        for v in p.size {
            h.write_fx(v);
        }
        h.write_u32(p.cap);
        h.write_u32(u32::from(self.continuous));
        h.write_u32(self.spawn_credit as u32);
        h.write_u32(self.burst_pending);
        h.write_pos(self.position);
        h.write_u32(self.live as u32);
        for (slot, particle) in self.particles() {
            h.write_u32(slot);
            h.write_pos(particle.position);
            h.write_fx(particle.velocity.x);
            h.write_fx(particle.velocity.y);
            h.write_u32(particle.age);
            h.write_u32(particle.lifetime);
            for v in particle.size {
                h.write_fx(v);
            }
        }
    }

    /// Pushes one sprite, circle or square per live particle with ids `id_base + slot`. On layer 0 circles are
    /// `DrawItem::Circle`s; on any other layer they and every square are `DrawItem::Fill`s on that layer.
    /// Newly spawned particles snap so a reused slot never interpolates from its old particle.
    pub fn draw(&self, out: &mut DrawList, id_base: u32) {
        let sprite = self.params.sprite;
        for (slot, particle) in self.particles() {
            let color = self.color_for(particle);
            let size = self.size_for(particle);
            let id = id_base.wrapping_add(slot);
            let snap = particle.age == 0;
            if let Some(sprite) = sprite {
                let frames = sprite.frames();
                let frame = if frames == 0 {
                    0
                } else {
                    ((particle.age / self.params.sprite_ticks.max(1)) % u32::from(frames)) as u16
                };
                let half = Vec2Fx::new(size, size);
                out.push(
                    id,
                    snap,
                    DrawItem::Sprite {
                        center: particle.position,
                        half,
                        sprite,
                        frame,
                        flip_x: false,
                        tint: color,
                        layer: self.params.layer,
                    },
                );
            } else if self.params.shape == ParticleShape::Square {
                let (center, half) = snap_square(particle.position, size, self.params.pixel);
                let half = Vec2Fx::new(half, half);
                out.push(id, snap, self.fill(center, half, FillShape::Rect, color));
            } else if self.params.layer != 0 {
                let half = Vec2Fx::new(size, size);
                let fill = self.fill(particle.position, half, FillShape::Ellipse, color);
                out.push(id, snap, fill);
            } else {
                out.push(
                    id,
                    snap,
                    DrawItem::Circle {
                        center: particle.position,
                        radius: size,
                        color,
                    },
                );
            }
        }
    }

    fn fill(&self, center: WorldPos, half: Vec2Fx, shape: FillShape, color: Color) -> DrawItem {
        DrawItem::Fill {
            center,
            half,
            shape,
            color: Rgba::from(color),
            layer: self.params.layer,
        }
    }

    fn color_for(&self, particle: &Particle) -> Color {
        let stops = &self.params.colors;
        let count = stops.len() as u64;
        if self.params.smooth_colors && count >= 2 {
            return smooth_color(stops, particle.age, particle.lifetime);
        }
        let index = (u64::from(particle.age) * count / u64::from(particle.lifetime.max(1)))
            .min(count.saturating_sub(1));
        stops[index as usize]
    }

    fn size_for(&self, particle: &Particle) -> Fx {
        let fraction = if particle.lifetime <= 1 {
            Fx::ZERO
        } else {
            Fx(((u64::from(particle.age) << 16) / u64::from(particle.lifetime - 1).max(1)) as i32)
        };
        let start = i64::from(particle.size[0].raw());
        let end = i64::from(particle.size[1].raw());
        Fx((start + (((end - start) * i64::from(fraction.raw())) >> 16)) as i32)
    }

    fn advance(&mut self) {
        let gravity = self.params.gravity;
        let drag = self.params.drag;
        for slot in &mut *self.slots {
            let Some(particle) = slot else {
                continue;
            };
            particle.velocity = particle.velocity.add(gravity).scale(drag);
            particle.position = particle.position.offset(particle.velocity);
            particle.age = particle.age.saturating_add(1);
            if particle.age >= particle.lifetime {
                *slot = None;
                self.live -= 1;
            }
        }
    }
}

/// A square of half size `half` at `center` with its width a whole number of `pixel`s (at least one) and its edges
/// on the `pixel` grid; unchanged when `pixel` is zero.
fn snap_square(center: WorldPos, half: Fx, pixel: Fx) -> (WorldPos, Fx) {
    let p = i64::from(pixel.raw());
    if p <= 0 {
        return (center, half);
    }
    let round = |v: i64| (v + p / 2).div_euclid(p) * p;
    let width = round(2 * i64::from(half.raw())).max(p);
    let half = width / 2;
    let mut snapped = center;
    for axis in 0..2 {
        let edge = round(i64::from(center.local[axis].raw()) - half);
        snapped.local[axis] = Fx((edge + half) as i32);
    }
    (snapped.rebase(), Fx(half as i32))
}

fn spawn(
    params: &Params,
    position: WorldPos,
    seed: u32,
    tick: u32,
    id: u32,
    slot: u32,
) -> Particle {
    let stream = |base: u32| base.wrapping_add(slot.wrapping_mul(STREAM_STRIDE));
    let lifetime = pick_u32(
        params.lifetime,
        rand(seed, tick, id, stream(STREAM_LIFETIME)),
    );
    let speed = pick_fx(params.speed, rand(seed, tick, id, stream(STREAM_SPEED)));
    let offset = random_unit(seed, tick, id, stream(STREAM_DIRECTION));
    let direction = params.direction.add(offset.scale(params.spread));
    let direction = if direction == Vec2Fx::ZERO {
        params.direction
    } else {
        direction.normalize_or_zero()
    };
    Particle {
        position,
        velocity: direction.scale(speed),
        age: 0,
        lifetime,
        size: params.size,
    }
}

pub(crate) fn pick_u32(range: [u32; 2], random: u32) -> u32 {
    let span = u64::from(range[1] - range[0]);
    let choices = span.saturating_add(1).min(u64::from(u32::MAX)) as u32;
    range[0].saturating_add(rand_below(random, choices))
}

pub(crate) fn pick_fx(range: [Fx; 2], random: u32) -> Fx {
    let span = i64::from(range[1].0) - i64::from(range[0].0);
    if span <= 0 {
        return range[0];
    }
    let choices = (span as u64).saturating_add(1).min(u64::from(u32::MAX)) as u32;
    range[0].add(Fx(rand_below(random, choices) as i32))
}

fn random_unit(seed: u32, tick: u32, id: u32, stream: u32) -> Vec2Fx {
    let unit = i64::from(Fx::ONE.raw());
    let choices = (2 * unit) as u32;
    let limit = (unit * unit) as u64;
    for attempt in 0..8u32 {
        let sx = stream.wrapping_add(attempt.wrapping_mul(2));
        let x = Fx(rand_below(rand(seed, tick, id, sx), choices) as i32 - Fx::ONE.raw());
        let y = Fx(
            rand_below(rand(seed, tick, id, sx.wrapping_add(1)), choices) as i32 - Fx::ONE.raw(),
        );
        let vector = Vec2Fx::new(x, y);
        let length_sq = vector.length_sq_raw();
        if length_sq > 0 && length_sq <= limit {
            return vector.normalize_or_zero();
        }
    }
    Vec2Fx::new(Fx::ONE, Fx::ZERO)
}

/// The colour at `age` of a particle living `lifetime` ticks, blended between neighbouring `stops` (at least two) by
/// CL contract rule 4: `L = max(lifetime - 1, 1)`, `p = min(age, L) * (n - 1)`, `i = min(p / L, n - 2)`,
/// `t = p - i * L`, each sRGB byte and alpha `(stop[i] * (L - t) + stop[i + 1] * t) / L` rounding down, in `u64`.
/// Where `t` is 0 the particle draws `stop[i]` itself, so a palette stop stays a palette colour.
pub(crate) fn smooth_color(stops: &[Color], age: u32, lifetime: u32) -> Color {
    let n = stops.len() as u64;
    let l = u64::from(lifetime.saturating_sub(1).max(1));
    let p = u64::from(age).min(l) * (n - 1);
    let i = (p / l).min(n - 2);
    let t = p - i * l;
    let i = i as usize;
    if t == 0 {
        return stops[i];
    }
    let (a, b) = (stops[i].rgba(), stops[i + 1].rgba());
    // At most 255 * L / L, so the result fits a byte.
    let mix = |x: u8, y: u8| ((u64::from(x) * (l - t) + u64::from(y) * t) / l) as u8;
    Color::Rgba(Rgba::new(
        mix(a.r, b.r),
        mix(a.g, b.g),
        mix(a.b, b.b),
        mix(a.a, b.a),
    ))
}
