//! The CPU opponent. It reads the round like a player would and answers with a [`Pad`]; its plans and rolls live in
//! the state, so a match against it replays from the recorded pads like any other.
//!
//! It is meant to be fun to beat: it thinks again only every quarter second or so, keeps to the edge of its jab's
//! reach, lines up in depth a little off, and before every heavy it stands still for a beat, so the big wind-up
//! can be seen coming. After a run of hits on a player near a stage edge it backs off toward the middle rather than
//! pinning them there.

use super::fight::{Act, BODY, EDGE, Fight, Fighter, Pad};
use linterna::fixed::rand;
use linterna::prelude::*;
use serde::Serialize;

/// What the CPU is doing until it thinks again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Plan {
    /// Walk in to jab range, lined up in depth.
    Approach,
    /// Jab when in reach, up to the number of jabs left.
    Poke(u8),
    /// Stand still for the telegraph, then throw a heavy.
    Ready(u32),
    /// Walk away along the floor: toward the middle when true, otherwise away from the other fighter.
    Retreat(bool),
    /// Step up or down the floor, out of line.
    Circle(i8),
    Wait,
}

/// How quick and how exact a CPU is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Level {
    /// Ticks between decisions, the least and the spread above it.
    pub think: [u32; 2],
    /// The most it lines up wrong in depth, in pixels.
    pub depth_error: u32,
    /// Ticks it stands still before a heavy.
    pub telegraph: u32,
}

impl Level {
    /// The opponent in a match.
    pub const NORMAL: Level = Level {
        think: [14, 14],
        depth_error: 6,
        telegraph: 14,
    };
    /// A sharper fighter, standing in for a good player in tests.
    pub const SHARP: Level = Level {
        think: [4, 4],
        depth_error: 0,
        telegraph: 4,
    };
}

#[derive(Clone, Debug, Serialize)]
pub struct Cpu {
    /// Which fighter it plays.
    pub me: usize,
    pub level: Level,
    pub plan: Plan,
    /// The fight clock tick it thinks again on.
    pub until: u32,
    /// How far off in depth it lines up this time.
    pub aim: i32,
    /// Hits landed since it last backed off.
    pub streak: u32,
    /// The other fighter's health on the last tick, to count its own hits.
    pub foe_hp: u32,
    /// Last tick's pad, so a button is let go between presses.
    pub last: Pad,
}

impl Cpu {
    pub fn new(me: usize, level: Level) -> Cpu {
        Cpu {
            me,
            level,
            plan: Plan::Wait,
            until: 0,
            aim: 0,
            streak: 0,
            foe_hp: u32::MAX,
            last: Pad::default(),
        }
    }

    /// This tick's pad for the CPU's fighter.
    pub fn think(&mut self, fight: &Fight) -> Pad {
        let pad = self.choose(fight);
        self.last = pad;
        pad
    }

    fn roll(&self, fight: &Fight, stream: u32) -> u32 {
        rand(fight.seed, fight.clock, self.me as u32 + 10, stream)
    }

    fn choose(&mut self, fight: &Fight) -> Pad {
        let (me, foe) = (&fight.fighters[self.me], &fight.fighters[1 - self.me]);
        if foe.hp < self.foe_hp && self.foe_hp != u32::MAX {
            self.streak += 1;
        }
        self.foe_hp = foe.hp;
        if fight.outcome.is_some() || matches!(me.act, Act::Hit | Act::Ko) {
            return Pad::default();
        }
        if fight.clock >= self.until {
            self.decide(fight, me, foe);
        }
        let reach = me.stats().reach + BODY - Fx::from_int(4);
        let dx = foe.pos.x - me.pos.x;
        let dy = foe.pos.y + Fx::from_int(self.aim) - me.pos.y;
        let toward =
            |d: Fx, dead: i32| i8::from(d > Fx::from_int(dead)) - i8::from(d < -Fx::from_int(dead));
        let lined = dy.abs() <= Fx::from_int(5);
        let in_reach = dx.abs() <= reach && dx.abs() >= Fx::from_int(14);
        let approach = Pad {
            axis: [
                if dx.abs() > reach - Fx::from_int(4) {
                    toward(dx, 0)
                } else {
                    0
                },
                toward(dy, 3),
            ],
            ..Pad::default()
        };
        let free = me.punching().is_none();
        match self.plan {
            Plan::Approach => approach,
            Plan::Poke(left) => {
                if !(in_reach && lined) {
                    return approach;
                }
                let press = free && !self.last.jab && left > 0;
                if press {
                    self.plan = Plan::Poke(left - 1);
                }
                Pad {
                    jab: press,
                    ..Pad::default()
                }
            }
            Plan::Ready(wait) => {
                if wait > 0 {
                    self.plan = Plan::Ready(wait - 1);
                    return Pad::default();
                }
                self.plan = Plan::Wait;
                Pad {
                    heavy: free && in_reach && lined,
                    ..Pad::default()
                }
            }
            Plan::Retreat(middle) => {
                let away = if middle {
                    toward(-me.pos.x, 8)
                } else {
                    -toward(dx, 0)
                };
                Pad {
                    axis: [away, -toward(dy, 3)],
                    ..Pad::default()
                }
            }
            Plan::Circle(dir) => Pad {
                axis: [0, dir],
                ..Pad::default()
            },
            Plan::Wait => Pad::default(),
        }
    }

    /// Picks the next plan and when to think again.
    fn decide(&mut self, fight: &Fight, me: &Fighter, foe: &Fighter) {
        let [least, spread] = self.level.think;
        self.until = fight.clock + least + self.roll(fight, 1) % (spread + 1);
        let error = self.level.depth_error as i32;
        self.aim = (self.roll(fight, 2) % (2 * error as u32 + 1)) as i32 - error;
        let r = self.roll(fight, 3) % 100;
        let dist = (foe.pos.x - me.pos.x).abs();
        let reach = me.stats().reach + BODY;
        let near_edge = foe.pos.x.abs() > EDGE - Fx::from_int(40);
        let inside =
            me.pos.x.abs() < foe.pos.x.abs() && (me.pos.x > Fx::ZERO) == (foe.pos.x > Fx::ZERO);
        let foe_swinging = foe
            .punching()
            .is_some_and(|heavy| foe.t < foe.active(heavy).end);
        let foe_open = foe
            .punching()
            .is_some_and(|heavy| foe.t >= foe.active(heavy).end);
        self.plan = if near_edge && inside && self.streak >= 2 {
            self.streak = 0;
            self.until = fight.clock + 70 + self.roll(fight, 4) % 30;
            Plan::Retreat(true)
        } else if foe_swinging && dist < reach + Fx::from_int(12) && r < 60 {
            if r < 35 {
                Plan::Retreat(false)
            } else {
                Plan::Circle(if me.pos.y > foe.pos.y { 1 } else { -1 })
            }
        } else if foe_open && dist <= reach && r < 55 {
            Plan::Ready(self.level.telegraph / 2)
        } else if dist > reach + Fx::from_int(10) {
            if r < 85 { Plan::Approach } else { Plan::Wait }
        } else if r < 50 {
            Plan::Poke(1 + (r % 2) as u8)
        } else if r < 72 {
            Plan::Ready(self.level.telegraph)
        } else if r < 86 {
            Plan::Retreat(false)
        } else {
            Plan::Circle(if r.is_multiple_of(2) { 1 } else { -1 })
        };
    }
}
