//! The skill layer (rule 6): between a bot's intent and the input played, a profile adds reaction time, hesitation,
//! a minimum hold, aim error, missed presses and one-handed play. Pure: its state lives with the run.

use crate::accuracy;
use crate::crank::CrankIntent;
use crate::profile::Hands;
use fixed::Rng;
use game::PlayerInput;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// What a bot wants to do this tick, before the skill layer degrades it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Intent {
    /// Axis `-1..=1` per component, and buttons.
    pub player: PlayerInput,
    /// As `Inputs::aim`.
    pub aim: Option<[i16; 2]>,
    /// The crank, for player one of a game with [`Game::CRANK`](game::Game::CRANK); no one else has one.
    pub crank: CrankIntent,
}

/// A human skill level, in milliseconds and degrees (rule 6). Presets are in `presets` (DG-2b).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillProfile {
    pub name: String,
    /// A per-run constant delay, drawn uniformly from this inclusive range.
    pub reaction_ms: [u32; 2],
    /// Extra delay before each change, drawn per change from `0..=hesitation_ms`.
    pub hesitation_ms: u32,
    /// A held input stays at least this long.
    pub min_hold_ms: u32,
    /// Aim, axis direction and where the crank points are turned by up to this many degrees, triangular distribution.
    pub aim_error_deg: u32,
    /// Each new press is missed with this probability per 1000.
    pub press_miss_per_mille: u32,
    pub hands: Hands,
}

/// A `SkillProfile` in ticks: milliseconds become `ceil(ms * tick_rate / 1000)` (rule 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TickProfile {
    pub reaction: [u32; 2],
    pub hesitation: u32,
    pub min_hold: u32,
    pub aim_error_deg: u32,
    pub press_miss_per_mille: u32,
    pub hands: Hands,
}

/// `ceil(ms * tick_rate / 1000)`.
pub fn ms_to_ticks(ms: u32, tick_rate: u32) -> u32 {
    (u64::from(ms) * u64::from(tick_rate)).div_ceil(1000) as u32
}

impl SkillProfile {
    /// The identity: no delay, hesitation, hold, error or misses, both hands (rule 7).
    pub fn perfect() -> SkillProfile {
        SkillProfile {
            name: "perfect".into(),
            reaction_ms: [0, 0],
            hesitation_ms: 0,
            min_hold_ms: 0,
            aim_error_deg: 0,
            press_miss_per_mille: 0,
            hands: Hands::Both,
        }
    }

    /// The profile converted to ticks at `tick_rate`.
    pub fn ticks(&self, tick_rate: u32) -> TickProfile {
        TickProfile {
            reaction: self.reaction_ms.map(|ms| ms_to_ticks(ms, tick_rate)),
            hesitation: ms_to_ticks(self.hesitation_ms, tick_rate),
            min_hold: ms_to_ticks(self.min_hold_ms, tick_rate),
            aim_error_deg: self.aim_error_deg,
            press_miss_per_mille: self.press_miss_per_mille,
            hands: self.hands,
        }
    }
}

/// The degraded input stream for one bot in one run.
#[derive(Clone, Debug)]
pub struct Skilled {
    profile: TickProfile,
    /// Intents waiting out the reaction delay.
    delay: VecDeque<Intent>,
    /// `R`, drawn at run start.
    reaction: u32,
    /// The last candidate the layer accepted, before degradation: every change is detected against it.
    accepted: Intent,
    /// `accepted` after accuracy, before missed presses and hands.
    turned: Intent,
    /// What is played.
    output: Intent,
    /// The ready tick of a change in progress.
    pending: Option<u32>,
    /// The tick `accepted` last changed.
    held_since: u32,
    /// Buttons whose press was missed, held released until the candidate releases them.
    suppressed: u16,
    rng: Rng,
    acceptances: u32,
}

impl Skilled {
    /// A fresh layer for one run. `rng` is stream `slot + 4` of the slot's bot seed (rule 6); the reaction delay is
    /// drawn from it now when its range is not a single value.
    pub fn new(profile: &SkillProfile, tick_rate: u32, mut rng: Rng) -> Skilled {
        let profile = profile.ticks(tick_rate);
        let [lo, hi] = profile.reaction;
        let reaction = match hi > lo {
            true => lo + rng.below(hi - lo + 1),
            false => lo,
        };
        Skilled {
            profile,
            delay: VecDeque::new(),
            reaction,
            accepted: Intent::default(),
            turned: Intent::default(),
            output: Intent::default(),
            pending: None,
            held_since: 0,
            suppressed: 0,
            rng,
            acceptances: 0,
        }
    }

    /// The input actually played on tick `tick`, from the bot's intent for that tick. Call once per tick, in order.
    pub fn play(&mut self, tick: u32, intent: Intent) -> Intent {
        self.delay.push_back(intent);
        let candidate = match self.delay.len() as u32 > self.reaction {
            true => self.delay.pop_front().unwrap_or_default(),
            false => Intent::default(),
        };
        if candidate == self.accepted {
            self.pending = None;
            return self.output;
        }
        let ready = match self.pending {
            Some(ready) => ready,
            None => {
                let h = match self.profile.hesitation {
                    0 => 0,
                    max => self.rng.below(max + 1),
                };
                let ready = (tick + h).max(self.held_since + self.profile.min_hold);
                self.pending = Some(ready);
                ready
            }
        };
        if tick >= ready {
            self.accept(tick, candidate);
        }
        self.output
    }

    fn accept(&mut self, tick: u32, c: Intent) {
        let prev = self.accepted;
        self.accepted = c;
        self.held_since = tick;
        self.pending = None;
        self.acceptances += 1;
        // Accuracy: only parts that changed are turned again.
        let axis = c.player.axis;
        if axis == [0, 0] {
            self.turned.player.axis = [0, 0];
        } else if axis != prev.player.axis {
            self.turned.player.axis = self.turn_axis(axis);
        }
        match c.aim {
            None => self.turned.aim = None,
            Some(aim) if c.aim != prev.aim => self.turned.aim = self.turn_aim(aim),
            Some(_) => {}
        }
        if c.crank != prev.crank {
            self.turned.crank = self.turn_crank(c.crank);
        }
        self.turned.player.buttons = c.player.buttons;
        let mut out = self.turned;
        // Missed presses, lowest newly pressed bit first.
        let pressed = c.player.buttons & !prev.player.buttons;
        let miss = self.profile.press_miss_per_mille;
        for bit in (0..16).map(|i| 1u16 << i).filter(|b| pressed & b != 0) {
            if miss > 0 && self.rng.chance(miss, 1000) {
                self.suppressed |= bit;
            }
        }
        self.suppressed &= c.player.buttons;
        out.player.buttons &= !self.suppressed;
        // Hands.
        if let Hands::One {
            buttons,
            axis,
            one_at_a_time,
        } = self.profile.hands
        {
            out.player.buttons &= buttons;
            if !axis {
                out.player.axis = [0, 0];
                out.aim = None;
                out.crank = CrankIntent::default();
            }
            if one_at_a_time {
                // What the hand could be on, first choice first, and whether it changed.
                let uses = [
                    (
                        out.player.buttons != 0,
                        c.player.buttons != prev.player.buttons,
                    ),
                    (out.crank.takes_a_hand(), c.crank != prev.crank),
                    (out.player.axis != [0, 0], c.player.axis != prev.player.axis),
                ];
                let on = (uses.iter().position(|(used, changed)| *used && *changed))
                    .or_else(|| uses.iter().position(|(used, _)| *used));
                if on != Some(0) {
                    out.player.buttons = 0;
                }
                if on != Some(1) && out.crank.takes_a_hand() {
                    out.crank = CrankIntent::default();
                }
                if on != Some(2) {
                    out.player.axis = [0, 0];
                }
            }
        }
        self.output = out;
    }

    /// The axis direction after aim error; one angle draw when the profile has an error.
    fn turn_axis(&mut self, axis: [i8; 2]) -> [i8; 2] {
        let degrees = accuracy::error_angle(self.profile.aim_error_deg, &mut self.rng);
        accuracy::turn_axis(axis, degrees)
    }

    /// The aim after aim error; one angle draw when the profile has an error.
    fn turn_aim(&mut self, aim: [i16; 2]) -> Option<[i16; 2]> {
        let degrees = accuracy::error_angle(self.profile.aim_error_deg, &mut self.rng);
        accuracy::turn_aim(aim, degrees)
    }

    /// The crank after aim error; one angle draw when it points somewhere and the profile has an error.
    fn turn_crank(&mut self, crank: CrankIntent) -> CrankIntent {
        if !matches!(crank, CrankIntent::Point { .. }) {
            return crank;
        }
        crank.off_by(accuracy::error_angle(
            self.profile.aim_error_deg,
            &mut self.rng,
        ))
    }

    /// The reaction delay `R` in ticks drawn for this run.
    pub fn reaction(&self) -> u32 {
        self.reaction
    }

    /// How many candidates the layer has accepted.
    pub fn acceptances(&self) -> u32 {
        self.acceptances
    }

    /// The layer's own random stream (its draw count shows which draws were made).
    pub fn rng(&self) -> &Rng {
        &self.rng
    }
}
