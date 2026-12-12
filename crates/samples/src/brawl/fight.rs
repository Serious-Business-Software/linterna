//! One round between two brawlers. Everything here is simulation: fixed point in art pixels, hashed, and driven only
//! by one [`Pad`] per fighter per tick, so a round replays exactly from its recorded pads.
//!
//! The floor is seen from the side with depth: `x` runs along it and `y` is the feet's depth, higher is farther and
//! drawn higher up the screen. A punch lands only on a body at about the same depth, in front of the fist, while the
//! move's active frames show. Moves take their timing from the brawler's Aseprite tags played at its tempo. As in
//! Juice lab, every hit keeps the camera shake, the hit flash and the sparks' bookkeeping whatever is switched on,
//! and hit stop and slow motion are the round's [`Rules`].

use super::roster::{Anim, Brawler, Stats, dust, spark};
pub use super::rules::Rules;
use linterna::fixed::rand;
use linterna::game::serde_fx;
use linterna::prelude::*;
use serde::Serialize;

const fn fx(n: i32, d: i32) -> Fx {
    Fx::ratio(n, d)
}

/// How far either way along the floor a body may stand.
pub const EDGE: Fx = Fx::from_int(214);
/// The nearest and farthest depth of a fighter's feet.
pub const NEAR: Fx = Fx::from_int(-124);
pub const FAR: Fx = Fx::from_int(-62);
/// How far apart in depth a punch still lands.
pub const DEPTH_REACH: Fx = Fx::from_int(9);
/// Half a body's width, as a punch sees it.
pub const BODY: Fx = Fx::from_int(13);
/// Bodies at about the same depth are kept this far apart.
const PERSONAL: Fx = Fx::from_int(24);
pub const MAX_HP: u32 = 100;
/// A round lasts a minute of fight time.
pub const ROUND_TICKS: u32 = 60 * 60;
/// Ticks a hit body shows white (when the flash effect is on).
pub const FLASH_TICKS: u32 = 10;
/// The camera follows the pair this far either way, so the view never leaves the 480 pixel stage.
pub const CAMERA_RANGE: Fx = Fx::from_int(26);
const FRICTION: Fx = fx(17, 20);
const JAB_STUN: u32 = 17;
const HEAVY_STUN: u32 = 30;
const OUTRO_KO: u32 = 170;
const OUTRO_TIME: u32 = 120;

/// One tick of a fighter's controls: a direction, and whether the jab and heavy buttons are held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Pad {
    pub axis: [i8; 2],
    pub jab: bool,
    pub heavy: bool,
}

impl Pad {
    /// A player's input: the axis, the action button as jab and the secondary button as heavy.
    pub fn from_input(input: PlayerInput) -> Pad {
        let input = input.clamped();
        Pad {
            axis: input.axis,
            jab: input.buttons & buttons::ACTION != 0,
            heavy: input.buttons & buttons::SECONDARY != 0,
        }
    }

    /// Both pads at once, so one player can use either half of the keyboard.
    pub fn or(self, other: Pad) -> Pad {
        let axis = [0, 1].map(|i| (self.axis[i] + other.axis[i]).clamp(-1, 1));
        Pad {
            axis,
            jab: self.jab || other.jab,
            heavy: self.heavy || other.heavy,
        }
    }

    /// One byte, for the round's recording.
    pub fn pack(self) -> u8 {
        let [x, y] = self.axis.map(|a| (a.clamp(-1, 1) + 1) as u8);
        x | (y << 2) | (u8::from(self.jab) << 4) | (u8::from(self.heavy) << 5)
    }

    /// The pad [`Pad::pack`] wrote.
    pub fn unpack(byte: u8) -> Pad {
        Pad {
            axis: [byte & 3, (byte >> 2) & 3].map(|a| a.min(2) as i8 - 1),
            jab: byte & 16 != 0,
            heavy: byte & 32 != 0,
        }
    }
}

/// What a fighter is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Act {
    Idle,
    Walk,
    Jab,
    Heavy,
    Hit,
    Ko,
}

/// Something for the speakers, turned into a sound event by the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Cue {
    Whoosh {
        heavy: bool,
    },
    Punch {
        heavy: bool,
    },
    /// A brawler's shout: 1 and 2 for jabs, 3 for a heavy.
    Effort(Brawler, u8),
    Hurt(Brawler),
    Ko(Brawler),
    /// A knocked-out body hits the floor.
    Fall,
    Gasp,
    /// Clank winds its key for a heavy.
    Ratchet,
    /// The round ended on the clock.
    Time,
}

/// A hit spark or a dust puff, born at `born` updates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Puff {
    pub dust: bool,
    #[serde(with = "serde_fx::vec2")]
    pub pos: Vec2Fx,
    pub born: u64,
    pub flip: bool,
}

impl Spark for Puff {
    fn born(&self) -> u64 {
        self.born
    }
}

impl HashState for Puff {
    fn hash(&self, h: &mut StateHasher) {
        h.write(&(self.dust, self.born, self.flip));
        h.write(&self.pos);
    }
}

/// The most sparks and puffs showing at once; a new one past it replaces the oldest.
pub const MAX_PUFFS: usize = 12;

/// How a round ended. `winner` is `None` for a double knockout or a draw on the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Outcome {
    pub winner: Option<usize>,
    pub ko: bool,
    pub perfect: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Fighter {
    pub brawler: Brawler,
    /// `x` along the floor and `y` the feet's depth.
    #[serde(with = "serde_fx::vec2")]
    pub pos: Vec2Fx,
    #[serde(with = "serde_fx")]
    pub vel: Fx,
    /// Facing right, toward `+x`; the sprite is mirrored otherwise.
    pub right: bool,
    pub hp: u32,
    /// Health as the bar's trailing red part shows it, catching up after a beat.
    pub shown: u32,
    pub act: Act,
    /// Updates into the current act.
    pub t: u32,
    /// The current punch already landed.
    pub landed: bool,
    pub stun: u32,
    pub flash: u32,
    /// A punch pressed late in another, started as soon as that one ends: 0 none, 1 jab, 2 heavy.
    pub queued: u8,
    /// Updates spent walking, for the walk cycle and Clank's stop-and-go.
    pub walked: u32,
    pub hurt_wait: u32,
    pub jabs: u32,
}

impl Fighter {
    fn new(brawler: Brawler, x: i32, right: bool) -> Fighter {
        Fighter {
            brawler,
            pos: Vec2Fx::new(Fx::from_int(x), Fx::from_int(-92)),
            vel: Fx::ZERO,
            right,
            hp: MAX_HP,
            shown: MAX_HP,
            act: Act::Idle,
            t: 0,
            landed: false,
            stun: 0,
            flash: 0,
            queued: 0,
            walked: 0,
            hurt_wait: 0,
            jabs: 0,
        }
    }

    pub fn stats(&self) -> Stats {
        self.brawler.stats()
    }

    /// The frames of the current punch at this brawler's tempo.
    pub fn move_ticks(&self, heavy: bool) -> Vec<u32> {
        let s = self.stats();
        let (anim, tempo) = if heavy {
            (Anim::Heavy, s.heavy_tempo)
        } else {
            (Anim::Jab, s.jab_tempo)
        };
        self.brawler.frame_ticks(anim, tempo)
    }

    /// The updates a punch can land on: the jab's extend and hold frames, the heavy's impact and hold.
    pub fn active(&self, heavy: bool) -> std::ops::Range<u32> {
        let f = self.move_ticks(heavy);
        let first = if heavy { 2 } else { 1 };
        let start: u32 = f[..first].iter().sum();
        start..start + f[first] + f[first + 1]
    }

    /// Whether the fighter is in a punch, and whether it is the heavy.
    pub fn punching(&self) -> Option<bool> {
        match self.act {
            Act::Jab => Some(false),
            Act::Heavy => Some(true),
            _ => None,
        }
    }

    /// The animation and the ticks into it to show, matching the act's own timing.
    pub fn anim(&self) -> (Anim, Vec<u32>, u32) {
        let s = self.stats();
        let (anim, tempo) = match self.act {
            Act::Idle => (Anim::Idle, 100),
            Act::Walk => (Anim::Walk, 100),
            Act::Jab => (Anim::Jab, s.jab_tempo),
            Act::Heavy => (Anim::Heavy, s.heavy_tempo),
            Act::Hit => (Anim::Hit, 100),
            Act::Ko => (Anim::Ko, 100),
        };
        let t = if self.act == Act::Walk {
            self.walked
        } else {
            self.t
        };
        (anim, self.brawler.frame_ticks(anim, tempo), t)
    }

    fn facing(&self) -> Fx {
        if self.right { Fx::ONE } else { -Fx::ONE }
    }

    fn start(&mut self, act: Act) {
        self.act = act;
        self.t = 0;
        self.landed = false;
    }
}

/// One round.
#[derive(Clone, Debug, Serialize)]
pub struct Fight {
    pub rules: Rules,
    pub seed: u32,
    pub fighters: [Fighter; 2],
    /// Whether winning this round wins the match, per fighter: a knockout that decides the match plays in slow
    /// motion when the rule is on.
    pub deciding: [bool; 2],
    /// Ticks stepped, frozen ones included.
    pub clock: u32,
    pub time: TimeScale,
    /// Only its shake moves, and only a view with shake on uses it.
    pub camera: Camera,
    #[serde(with = "serde_fx")]
    pub cam_x: Fx,
    pub held: [Pad; 2],
    pub puffs: HitSparks<Puff, MAX_PUFFS>,
    /// This tick's sounds.
    pub cues: Vec<Cue>,
    pub outcome: Option<Outcome>,
    pub outro: u32,
    pub over: bool,
    pub hits: u32,
}

impl Fight {
    /// A fresh round: `brawlers[0]` on the left facing right, `brawlers[1]` on the right.
    pub fn new(rules: Rules, seed: u32, brawlers: [Brawler; 2], deciding: [bool; 2]) -> Fight {
        let mut camera = Camera::new(WorldPos::from_units(Fx::ZERO, Fx::ZERO), Fx::from_int(120));
        camera.set_shake(seed, Fx::from_int(7), fx(1, 20));
        Fight {
            rules,
            seed,
            fighters: [
                Fighter::new(brawlers[0], -70, true),
                Fighter::new(brawlers[1], 70, false),
            ],
            deciding,
            clock: 0,
            time: TimeScale::default(),
            camera,
            cam_x: Fx::ZERO,
            held: [Pad::default(); 2],
            puffs: HitSparks::new(),
            cues: Vec::new(),
            outcome: None,
            outro: 0,
            over: false,
            hits: 0,
        }
    }

    /// Fight ticks left on the round's clock.
    pub fn time_left(&self) -> u32 {
        ROUND_TICKS.saturating_sub(self.time.updates() as u32)
    }

    /// One tick. The camera moves on every tick; the fighters only on ticks the time scale runs.
    pub fn step(&mut self, pads: [Pad; 2]) {
        self.cues.clear();
        if self.over {
            return;
        }
        self.clock += 1;
        let run = self.time.tick();
        self.camera.tick(u64::from(self.clock));
        let [a, b] = &self.fighters;
        let mid = ((a.pos.x + b.pos.x) / Fx::from_int(2)).clamp(-CAMERA_RANGE, CAMERA_RANGE);
        self.cam_x += (mid - self.cam_x) / Fx::from_int(10);
        if !run {
            return;
        }
        let now = self.time.updates();
        self.puffs.expire(now, |p| puff_ticks(p.dust));
        let pads = if self.outcome.is_some() {
            [Pad::default(); 2]
        } else {
            pads
        };
        for (i, pad) in pads.into_iter().enumerate() {
            self.control(i, pad);
        }
        self.held = pads;
        let hits = [0, 1].map(|i| self.lands(i));
        for (i, hit) in hits.into_iter().enumerate() {
            if hit {
                self.hit(i);
            }
        }
        self.separate();
        for i in 0..2 {
            self.slide(i);
        }
        self.judge();
        if self.outro > 0 {
            self.outro -= 1;
            self.over = self.outro == 0;
        }
    }

    /// Reads one fighter's pad and moves its act on by one update.
    fn control(&mut self, i: usize, pad: Pad) {
        let other = self.fighters[1 - i].pos;
        let press = |held: bool, was: bool| held && !was;
        let (jab, heavy) = (
            press(pad.jab, self.held[i].jab),
            press(pad.heavy, self.held[i].heavy),
        );
        let seed = self.seed;
        let clock = self.clock;
        let f = &mut self.fighters[i];
        f.t += 1;
        f.flash = f.flash.saturating_sub(1);
        f.hurt_wait = f.hurt_wait.saturating_sub(1);
        if f.shown > f.hp && f.stun == 0 && f.t.is_multiple_of(2) {
            f.shown -= 1;
        }
        let pressed = if heavy { 2 } else { u8::from(jab) };
        let mut cues = Vec::new();
        match f.act {
            Act::Ko => return,
            Act::Hit => {
                f.stun = f.stun.saturating_sub(1);
                if f.stun == 0 {
                    f.start(Act::Idle);
                }
                return;
            }
            Act::Jab | Act::Heavy => {
                let heavy = f.act == Act::Heavy;
                let ticks = f.move_ticks(heavy);
                let total: u32 = ticks.iter().sum();
                let active = f.active(heavy);
                if pressed > 0 && (f.t + 8 >= total || (f.landed && f.t >= active.end)) {
                    f.queued = pressed;
                }
                if heavy && f.t > ticks[0] && f.t <= ticks[0] + ticks[1] + ticks[2] {
                    let span = Fx::from_int((ticks[1] + ticks[2]) as i32);
                    f.pos.x += f.facing() * f.stats().lunge / span;
                }
                let cancel = f.landed && f.t >= active.end && f.queued > 0;
                if f.t < total && !cancel {
                    return;
                }
                f.start(Act::Idle);
            }
            Act::Idle | Act::Walk => {}
        }
        let next = if f.queued > 0 { f.queued } else { pressed };
        f.queued = 0;
        if next > 0 {
            let heavy = next == 2;
            f.start(if heavy { Act::Heavy } else { Act::Jab });
            f.right = other.x >= f.pos.x;
            cues.push(Cue::Whoosh { heavy });
            if heavy {
                cues.push(Cue::Effort(f.brawler, 3));
                if f.stats().clockwork {
                    cues.push(Cue::Ratchet);
                }
            } else {
                f.jabs += 1;
                if rand(seed, clock, i as u32, 7).is_multiple_of(3) {
                    cues.push(Cue::Effort(f.brawler, 1 + (f.jabs % 2) as u8));
                }
            }
            self.cues.extend(cues);
            return;
        }
        let s = f.stats();
        let dir = [pad.axis[0], pad.axis[1]].map(|a| Fx::from_int(i32::from(a)));
        let step = !s.clockwork || (f.walked / 8) % 3 != 2;
        if dir != [Fx::ZERO; 2] {
            if f.act != Act::Walk {
                f.start(Act::Walk);
            }
            f.walked += 1;
            if step {
                f.pos.x += dir[0] * s.walk;
                f.pos.y += dir[1] * s.step;
            }
        } else if f.act == Act::Walk {
            f.start(Act::Idle);
        }
        if (other.x - f.pos.x).abs() > Fx::from_int(4) {
            f.right = other.x > f.pos.x;
        }
    }

    /// Whether fighter `i`'s punch lands on the other this update.
    fn lands(&self, i: usize) -> bool {
        let (f, o) = (&self.fighters[i], &self.fighters[1 - i]);
        let Some(heavy) = f.punching() else {
            return false;
        };
        if f.landed || o.act == Act::Ko || !f.active(heavy).contains(&f.t) {
            return false;
        }
        let ahead = (o.pos.x - f.pos.x) * f.facing();
        let reach = f.stats().reach + BODY + if heavy { Fx::from_int(4) } else { Fx::ZERO };
        (o.pos.y - f.pos.y).abs() <= DEPTH_REACH && ahead > -Fx::from_int(6) && ahead <= reach
    }

    /// Fighter `i` lands its punch.
    fn hit(&mut self, i: usize) {
        let heavy = self.fighters[i].punching() == Some(true);
        let (s, dir, reach) = {
            let f = &mut self.fighters[i];
            f.landed = true;
            (f.stats(), f.facing(), f.stats().reach)
        };
        let from = self.fighters[i].pos;
        let o = &mut self.fighters[1 - i];
        let damage = if heavy { s.heavy_damage } else { s.jab_damage };
        o.hp = o.hp.saturating_sub(damage);
        o.flash = FLASH_TICKS;
        o.right = dir < Fx::ZERO;
        o.queued = 0;
        let ko = o.hp == 0;
        let knock = if ko {
            fx(13, 2)
        } else if heavy {
            Fx::from_int(5)
        } else {
            fx(11, 5)
        };
        o.vel = dir * knock * Fx::ratio(o.stats().knock_taken as i32, 100);
        let brawler = o.brawler;
        if ko {
            o.start(Act::Ko);
            o.stun = 0;
        } else {
            o.start(Act::Hit);
            o.stun = if heavy { HEAVY_STUN } else { JAB_STUN };
        }
        let hurt = o.hurt_wait == 0
            && (heavy || rand(self.seed, self.clock, 1 - i as u32, 9).is_multiple_of(3));
        if hurt && !ko {
            o.hurt_wait = 45;
            self.cues.push(Cue::Hurt(brawler));
        }
        let low = o.hp < 35;
        self.hits += 1;
        self.cues.push(Cue::Punch { heavy });
        if heavy && low && !ko {
            self.cues.push(Cue::Gasp);
        }
        let trauma = if ko {
            fx(4, 5)
        } else if heavy {
            fx(11, 20)
        } else {
            fx(3, 10)
        };
        self.camera.add_trauma(trauma);
        let contact = from + Vec2Fx::new(dir * (reach - Fx::from_int(2)), Fx::from_int(34));
        self.puff(false, contact, dir < Fx::ZERO);
        if heavy || ko {
            let feet = self.fighters[1 - i].pos;
            self.puff(true, feet, dir > Fx::ZERO);
        }
        if ko {
            self.cues.push(Cue::Ko(brawler));
            if self.rules.slow_motion && self.deciding[i] {
                self.time.slow_every(3, 150);
            }
        }
        if self.rules.hit_stop {
            self.time.hit_stop(if ko {
                14
            } else if heavy {
                8
            } else {
                5
            });
        }
    }

    fn puff(&mut self, dust: bool, pos: Vec2Fx, flip: bool) {
        let born = self.time.updates();
        self.puffs.push(Puff {
            dust,
            pos,
            born,
            flip,
        });
    }

    /// Keeps two standing bodies at about the same depth from overlapping, half each.
    fn separate(&mut self) {
        let [a, b] = &self.fighters;
        if a.act == Act::Ko || b.act == Act::Ko {
            return;
        }
        let gap = b.pos.x - a.pos.x;
        if (b.pos.y - a.pos.y).abs() >= Fx::from_int(12) || gap.abs() >= PERSONAL {
            return;
        }
        let sign = if gap > Fx::ZERO || (gap == Fx::ZERO && a.right) {
            Fx::ONE
        } else {
            -Fx::ONE
        };
        let push = (PERSONAL - gap.abs()) / Fx::from_int(2) * sign;
        self.fighters[0].pos.x -= push;
        self.fighters[1].pos.x += push;
    }

    /// Knockback, friction, the stage's edges (a body knocked into one bounces off), and a knocked-out body landing.
    fn slide(&mut self, i: usize) {
        let f = &mut self.fighters[i];
        f.pos.x += f.vel;
        f.vel *= FRICTION;
        let x = f.pos.x.clamp(-EDGE, EDGE);
        let bounce = x != f.pos.x && f.vel.abs() > Fx::from_int(2);
        if x != f.pos.x {
            f.vel = -f.vel / Fx::from_int(3);
        }
        f.pos = Vec2Fx::new(x, f.pos.y.clamp(NEAR, FAR));
        let ko = f.act == Act::Ko;
        let ticks = f.brawler.frame_ticks(Anim::Ko, 100);
        let landing = ko && f.t == ticks[0] + ticks[1];
        let (pos, right) = (f.pos, f.right);
        if bounce {
            self.puff(true, pos, right);
        }
        if landing {
            self.cues.push(Cue::Fall);
            self.puff(true, pos, !right);
        }
    }

    /// Ends the round on a knockout or the clock.
    fn judge(&mut self) {
        if self.outcome.is_some() {
            return;
        }
        let [a, b] = &self.fighters;
        let down = [a.hp == 0, b.hp == 0];
        let winner = |down: [bool; 2]| match down {
            [false, true] => Some(0),
            [true, false] => Some(1),
            _ => None,
        };
        let (outcome, outro) = if down.contains(&true) {
            (winner(down), OUTRO_KO)
        } else if self.time_left() == 0 {
            self.cues.push(Cue::Time);
            let lead = [a.hp > b.hp, b.hp > a.hp];
            (winner([lead[1], lead[0]]), OUTRO_TIME)
        } else {
            return;
        };
        let perfect = outcome.is_some_and(|w| self.fighters[w].hp == MAX_HP);
        self.outcome = Some(Outcome {
            winner: outcome,
            ko: down.contains(&true),
            perfect,
        });
        self.outro = outro;
    }

    /// The round's own hash: what a replay of it must reach.
    pub fn round_hash(&self) -> StateHash {
        let mut h = StateHasher::new();
        self.hash(&mut h);
        h.finish()
    }
}

/// How long a spark and a dust puff show, in updates.
pub fn puff_ticks(dust_puff: bool) -> u64 {
    let clip = if dust_puff { dust() } else { spark() };
    clip.frames().iter().map(|f| u64::from(f.ticks)).sum()
}

impl HashState for Fighter {
    fn hash(&self, h: &mut StateHasher) {
        h.write(&(self.brawler as u8, self.act as u8, self.right, self.landed));
        h.write(&self.pos);
        h.write(&self.vel);
        for v in [self.hp, self.shown, self.t, self.stun, self.flash] {
            h.write_u32(v);
        }
        h.write(&(self.queued, self.walked, self.hurt_wait, self.jabs));
    }
}

impl HashState for Fight {
    fn hash(&self, h: &mut StateHasher) {
        h.write(&(self.rules.hit_stop, self.rules.slow_motion, self.deciding));
        for v in [self.seed, self.clock, self.outro, self.hits] {
            h.write_u32(v);
        }
        self.time.hash_into(h);
        for f in &self.fighters {
            f.hash(h);
        }
        self.camera.hash_into(h);
        h.write(&self.cam_x);
        h.write(&self.held.map(Pad::pack));
        self.puffs.hash_into(h);
        let outcome = self
            .outcome
            .map(|o| (o.winner.map(|w| w as u32), o.ko, o.perfect));
        h.write(&(outcome, self.over));
    }
}
