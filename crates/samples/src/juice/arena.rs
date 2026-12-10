//! The fight itself: one boxer against three sparring bots, punches with knockback. Everything here is simulation:
//! fixed point, hashed, and driven only by one [`Pad`] per tick, so a round replays exactly from its recorded pads.
//!
//! Hits always add camera trauma, queue a spark burst and start a flash timer, whatever the player has switched
//! on: those are bookkeeping the drawing may use or ignore, so turning an effect on or off cannot change the fight.
//! Hit stop and slow motion are different: they decide which ticks run, so they are [`Rules`] fixed for a round.

use linterna::fixed::rand;
use linterna::game::{Emitter, EmitterConfig, serde_fx};
use linterna::prelude::*;
use serde::Serialize;

/// The rules a round is played with, fixed when it starts because they change which ticks the fight runs on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Rules {
    /// Freeze the fight for a few ticks on every hit.
    pub hit_stop: bool,
    /// Run the fight at a quarter speed for two seconds after the round's last knockout.
    pub slow_motion: bool,
}

/// One tick of the player's controls in the arena: a direction and whether punch is held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Pad {
    pub axis: [i8; 2],
    pub punch: bool,
}

impl Pad {
    /// Player one's input: the axis, and the action button as punch.
    pub fn from_input(input: PlayerInput) -> Pad {
        let input = input.clamped();
        Pad {
            axis: input.axis,
            punch: input.buttons & buttons::ACTION != 0,
        }
    }

    /// One byte, for the round's recording.
    pub fn pack(self) -> u8 {
        let [x, y] = self.axis.map(|a| (a.clamp(-1, 1) + 1) as u8);
        x | (y << 2) | (u8::from(self.punch) << 4)
    }

    /// The pad [`Pad::pack`] wrote.
    pub fn unpack(byte: u8) -> Pad {
        Pad {
            axis: [byte & 3, (byte >> 2) & 3].map(|a| a.min(2) as i8 - 1),
            punch: byte & 16 != 0,
        }
    }
}

const fn fx(n: i32, d: i32) -> Fx {
    Fx::ratio(n, d)
}

/// Every body's radius in world units.
pub const RADIUS: Fx = fx(1, 2);
/// Half the ring's width and height.
pub const HALF_W: Fx = fx(9, 1);
pub const HALF_H: Fx = fx(9, 2);
/// How far in front of the body the fist lands, and its radius.
pub const REACH: Fx = fx(17, 20);
pub const FIST: Fx = fx(8, 25);
/// A punch's length in updates, and the updates its fist can hit on.
pub const PUNCH_TICKS: u32 = 16;
pub const ACTIVE: std::ops::Range<u32> = 4..8;
/// Ticks of white a hit body shows (when the flash effect is on).
pub const FLASH_TICKS: u32 = 10;
/// A bot's wind-up before its swing lands, in updates.
pub const BOT_WINDUP: u32 = 36;
/// Hits each bot takes.
pub const BOT_HP: u32 = 3;
/// Updates the round runs on after its last knockout.
pub const OUTRO: u32 = 100;
/// The round ends by itself after two minutes.
pub const TIME_LIMIT: u32 = 60 * 120;

const PLAYER_SPEED: Fx = fx(3, 25);
const BOT_SPEED: Fx = fx(1, 25);
const FRICTION: Fx = fx(4, 5);
const HIT_KNOCK: Fx = fx(3, 10);
const KO_KNOCK: Fx = fx(11, 20);
const STUN: u32 = 20;
const BOT_REACH: Fx = fx(27, 20);
const BOT_COOLDOWN: u32 = 80;
const HIT_STOP: u32 = 5;
/// Updates after a bot's shove during which no bot can shove the player again.
pub const GUARD: u32 = 75;
/// Updates between one bot's swing ending and the next bot's starting: the bots take turns.
pub const SWING_GAP: u32 = 45;
/// How far bots that are not swinging keep from the player.
const HOVER: Fx = fx(12, 5);
const KO_STOP: u32 = 9;

/// A boxer: the player or a bot.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Fighter {
    #[serde(with = "serde_fx::vec2")]
    pub pos: Vec2Fx,
    #[serde(with = "serde_fx::vec2")]
    pub vel: Vec2Fx,
    /// A unit vector: where the fist goes.
    #[serde(with = "serde_fx::vec2")]
    pub facing: Vec2Fx,
    /// Hits left; 0 is knocked out. The player's is never lowered.
    pub hp: u32,
    /// Updates into the current punch or wind-up, 0 when idle.
    pub punch: u32,
    /// The bots the current punch has hit, one bit each, so a punch lands once per bot.
    pub hit_mask: u8,
    pub stun: u32,
    pub flash: u32,
    pub cooldown: u32,
    /// Updates left in which the player cannot be shoved, after a shove.
    pub guard: u32,
}

impl Fighter {
    fn new(pos: Vec2Fx, facing: Vec2Fx, hp: u32) -> Fighter {
        Fighter {
            pos,
            vel: Vec2Fx::ZERO,
            facing,
            hp,
            punch: 0,
            hit_mask: 0,
            stun: 0,
            flash: 0,
            cooldown: 0,
            guard: 0,
        }
    }

    /// Whether this punch's fist can hit now.
    pub fn striking(&self) -> bool {
        ACTIVE.contains(&self.punch)
    }

    /// Where the fist is drawn and hits.
    pub fn fist(&self) -> Vec2Fx {
        self.pos + self.facing * REACH
    }
}

impl HashState for Fighter {
    fn hash(&self, h: &mut StateHasher) {
        for v in [self.pos, self.vel, self.facing] {
            h.write(&v);
        }
        for v in [self.hp, self.punch, u32::from(self.hit_mask), self.stun] {
            h.write_u32(v);
        }
        h.write_u32(self.flash);
        h.write_u32(self.cooldown);
        h.write_u32(self.guard);
    }
}

/// One round in the ring.
#[derive(Clone, Debug, Serialize)]
pub struct Arena {
    pub rules: Rules,
    pub seed: u32,
    /// Ticks stepped, frozen ones included.
    pub clock: u32,
    pub time: TimeScale,
    pub player: Fighter,
    pub bots: [Fighter; 3],
    /// Whether punch was held on the last update, so holding it does not punch again.
    pub held: bool,
    /// Fixed on the ring; only its shake moves, and only a view with shake on uses it.
    pub camera: Camera,
    pub sparks: Emitter,
    /// Updates left after the last knockout before the round is over.
    pub outro: u32,
    pub over: bool,
    pub hits: u32,
    /// Updates before any bot may start a swing.
    pub next_swing: u32,
    /// Times a bot has shoved the player.
    pub shoves: u32,
}

/// The sparks a hit throws: a quick radial burst of warm dots.
pub fn spark_config() -> EmitterConfig {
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

/// The view of the whole ring, with room above and below for the labels.
pub fn ring_view() -> View {
    View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: fx(7, 1),
    }
}

impl Arena {
    /// A fresh round: the player on the left, the bots spread on the right by `seed`.
    pub fn new(rules: Rules, seed: u32) -> Arena {
        let left = Vec2Fx::new(-Fx::ONE, Fx::ZERO);
        let bots = std::array::from_fn(|i| {
            let jitter =
                |stream: u32| Fx((rand(seed, 0, i as u32, stream) % 65_536) as i32 - 32_768);
            let pos = Vec2Fx::new(
                Fx::from_int(3 + 2 * (i as i32 % 2)) + jitter(0),
                Fx::from_int(3 - 3 * i as i32) + jitter(1),
            );
            let mut bot = Fighter::new(pos, left, BOT_HP);
            bot.cooldown = 30 + 40 * i as u32 + rand(seed, 0, i as u32, 2) % 30;
            bot
        });
        let center = ring_view().center;
        let mut camera = Camera::new(center, ring_view().half_height);
        camera.set_shake(seed, fx(3, 5), fx(1, 20));
        let sparks = Emitter::new(spark_config(), center).expect("the spark config is valid");
        Arena {
            rules,
            seed,
            clock: 0,
            time: TimeScale::default(),
            player: Fighter::new(Vec2Fx::new(Fx::from_int(-5), Fx::ZERO), -left, 1),
            bots,
            held: false,
            camera,
            sparks,
            outro: 0,
            over: false,
            hits: 0,
            next_swing: SWING_GAP,
            shoves: 0,
        }
    }

    /// Bots still standing.
    pub fn standing(&self) -> usize {
        self.bots.iter().filter(|b| b.hp > 0).count()
    }

    /// One tick. The camera's shake moves on every tick; the fight and its sparks only on ticks the time scale runs.
    pub fn step(&mut self, pad: Pad) {
        if self.over {
            return;
        }
        self.clock += 1;
        let run = self.time.tick();
        self.camera.tick(u64::from(self.clock));
        if !run {
            return;
        }
        self.sparks.tick(self.seed, self.time.updates() as u32, 0);
        self.update(pad);
        if self.outro > 0 {
            self.outro -= 1;
            self.over = self.outro == 0;
        }
        self.over |= self.clock >= TIME_LIMIT;
    }

    fn update(&mut self, pad: Pad) {
        for body in std::iter::once(&mut self.player).chain(&mut self.bots) {
            count_down(body);
        }
        self.next_swing = self.next_swing.saturating_sub(1);
        let p = &mut self.player;
        let dir = Vec2Fx::new(
            Fx::from_int(i32::from(pad.axis[0])),
            Fx::from_int(i32::from(pad.axis[1])),
        )
        .normalize_or_zero();
        if p.stun == 0 && dir != Vec2Fx::ZERO {
            p.facing = dir;
            let speed = if p.punch == 0 {
                PLAYER_SPEED
            } else {
                PLAYER_SPEED / Fx::from_int(3)
            };
            p.pos += dir * speed;
        }
        if pad.punch && !self.held && p.punch == 0 && p.stun == 0 {
            p.punch = 1;
            p.hit_mask = 0;
        } else if p.punch > 0 {
            p.punch = (p.punch + 1) % (PUNCH_TICKS + 1);
        }
        self.held = pad.punch;
        if p.striking() {
            for i in 0..self.bots.len() {
                let b = &self.bots[i];
                let near = (b.pos - self.player.fist()).length() < FIST + RADIUS;
                if b.hp > 0 && self.player.hit_mask & (1 << i) == 0 && near {
                    self.hit(i);
                }
            }
        }
        for i in 0..self.bots.len() {
            self.bot(i);
        }
        self.separate();
        for body in std::iter::once(&mut self.player).chain(&mut self.bots) {
            slide(body);
        }
    }

    fn hit(&mut self, i: usize) {
        let p = self.player;
        let b = &mut self.bots[i];
        let away = (b.pos - p.pos).normalize_or_zero();
        let dir = if away == Vec2Fx::ZERO { p.facing } else { away };
        b.hp -= 1;
        b.stun = STUN;
        b.flash = FLASH_TICKS;
        if b.punch > 0 {
            b.punch = 0;
            self.next_swing = SWING_GAP;
        }
        let ko = b.hp == 0;
        b.vel = dir * if ko { KO_KNOCK } else { HIT_KNOCK };
        self.player.hit_mask |= 1 << i;
        self.hits += 1;
        self.camera
            .add_trauma(if ko { fx(3, 5) } else { fx(7, 20) });
        let contact = p.pos + dir * (RADIUS + RADIUS);
        self.sparks
            .set_position(WorldPos::from_units(contact.x, contact.y));
        self.sparks.burst(if ko { 30 } else { 14 });
        if self.rules.hit_stop {
            self.time.hit_stop(if ko { KO_STOP } else { HIT_STOP });
        }
        if ko && self.standing() == 0 {
            if self.rules.slow_motion {
                self.time.slow_every(4, 120);
            }
            self.outro = OUTRO;
        }
    }

    /// A bot keeps its distance until it is its turn, then walks up, winds up for a telegraphed swing, and shoves
    /// the player back if still in reach. One bot swings at a time, with a gap between swings, and a shoved player
    /// is guarded for a while, so the player always gets room to punch back.
    fn bot(&mut self, i: usize) {
        let player = self.player;
        let swinging = self.bots.iter().any(|b| b.punch > 0);
        let b = &mut self.bots[i];
        if b.hp == 0 || b.stun > 0 {
            return;
        }
        let to = player.pos - b.pos;
        let dir = to.normalize_or_zero();
        if dir != Vec2Fx::ZERO {
            b.facing = dir;
        }
        let dist = to.length();
        let turn = !swinging && self.next_swing == 0 && b.cooldown == 0 && player.guard == 0;
        if b.punch > 0 {
            b.punch += 1;
            if b.punch == BOT_WINDUP && dist < BOT_REACH && player.guard == 0 {
                // Shoved away from the bot and toward the middle, so the ropes do not pin the player.
                let middle = -player.pos.normalize_or_zero() * fx(3, 5);
                let away = (dir + middle).normalize_or_zero();
                self.player.vel = away * fx(1, 5);
                self.player.stun = 10;
                self.player.guard = GUARD;
                self.player.flash = FLASH_TICKS;
                self.player.punch = 0;
                self.shoves += 1;
                self.camera.add_trauma(fx(1, 4));
            }
            if b.punch >= BOT_WINDUP + 10 {
                b.punch = 0;
                b.cooldown = BOT_COOLDOWN;
                self.next_swing = SWING_GAP;
            }
        } else if turn && dist < BOT_REACH - fx(1, 5) {
            b.punch = 1;
        } else {
            let want = if turn { fx(4, 5) } else { HOVER };
            if dist > want + fx(1, 5) {
                b.pos += dir * BOT_SPEED;
            } else if dist < want - fx(1, 5) {
                b.pos -= dir * (BOT_SPEED / Fx::from_int(2));
            }
        }
    }

    /// Pushes overlapping standing bodies apart, half each, in index order; a bot touching the player moves alone, so
    /// bots cannot push the player into the ropes.
    fn separate(&mut self) {
        for a in 0..4 {
            for b in a + 1..4 {
                let [pa, pb] = [a, b].map(|n| self.body(n));
                if pa.hp == 0 || pb.hp == 0 {
                    continue;
                }
                let gap = pb.pos - pa.pos;
                let overlap = RADIUS + RADIUS - gap.length();
                if overlap > Fx::ZERO {
                    let dir = gap.normalize_or_zero();
                    let dir = if dir == Vec2Fx::ZERO {
                        Vec2Fx::new(Fx::ONE, Fx::ZERO)
                    } else {
                        dir
                    };
                    if a == 0 {
                        self.body_mut(b).pos += dir * overlap;
                    } else {
                        let push = dir * (overlap / Fx::from_int(2));
                        self.body_mut(a).pos -= push;
                        self.body_mut(b).pos += push;
                    }
                }
            }
        }
    }

    fn body(&self, n: usize) -> Fighter {
        if n == 0 {
            self.player
        } else {
            self.bots[n - 1]
        }
    }

    fn body_mut(&mut self, n: usize) -> &mut Fighter {
        if n == 0 {
            &mut self.player
        } else {
            &mut self.bots[n - 1]
        }
    }

    /// A simple bot for the player's side, for tests and demos: walk to the nearest standing bot and jab.
    pub fn autopilot(&self) -> Pad {
        let p = &self.player;
        let target = self
            .bots
            .iter()
            .filter(|b| b.hp > 0)
            .min_by_key(|b| (b.pos - p.pos).length_sq_raw());
        let Some(target) = target else {
            return Pad::default();
        };
        let to = target.pos - p.pos;
        let step = |c: Fx| i8::from(c > fx(1, 5)) - i8::from(c < -fx(1, 5));
        Pad {
            axis: [step(to.x), step(to.y)],
            punch: to.length() < fx(3, 2) && p.punch == 0 && !self.held,
        }
    }

    /// This round's own hash: what a replay of it must reach.
    pub fn round_hash(&self) -> StateHash {
        let mut h = StateHasher::new();
        self.hash(&mut h);
        h.finish()
    }
}

impl HashState for Arena {
    fn hash(&self, h: &mut StateHasher) {
        h.write(&(self.rules.hit_stop, self.rules.slow_motion));
        for v in [
            self.seed,
            self.clock,
            self.outro,
            self.hits,
            self.next_swing,
            self.shoves,
        ] {
            h.write_u32(v);
        }
        h.write(&(self.held, self.over));
        self.time.hash_into(h);
        self.player.hash(h);
        for b in &self.bots {
            b.hash(h);
        }
        self.camera.hash_into(h);
        self.sparks.hash(h);
    }
}

fn count_down(f: &mut Fighter) {
    f.guard = f.guard.saturating_sub(1);
    f.stun = f.stun.saturating_sub(1);
    f.flash = f.flash.saturating_sub(1);
    f.cooldown = f.cooldown.saturating_sub(1);
}

/// Moves a body by its knockback, slows it, and keeps it in the ring; a body knocked into the ropes bounces off.
fn slide(f: &mut Fighter) {
    f.pos += f.vel;
    f.vel *= FRICTION;
    let (w, h) = (HALF_W - RADIUS, HALF_H - RADIUS);
    let (x, y) = (f.pos.x.clamp(-w, w), f.pos.y.clamp(-h, h));
    if x != f.pos.x {
        f.vel.x = -f.vel.x / Fx::from_int(2);
    }
    if y != f.pos.y {
        f.vel.y = -f.vel.y / Fx::from_int(2);
    }
    f.pos = Vec2Fx::new(x, y);
}
