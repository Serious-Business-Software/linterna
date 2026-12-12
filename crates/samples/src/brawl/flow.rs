//! The game around the fight: the title, brawler and stage select, a best of three with the announcer's calls,
//! the victory screen, an attract-mode demo of two CPUs, and the replay of the last round with its hash check.

use super::cpu::{Cpu, Level};
use super::effects::Effects;
use super::fight::{Fight, Outcome, Pad};
use super::roster::{Brawler, Stage};
use super::sounds::{self, Line};
use linterna::fixed::rand;
use linterna::prelude::*;
use serde::Serialize;

/// Where the game is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Screen {
    Title,
    Select,
    Stages,
    Match,
    Victory,
}

/// Who plays: one player against the CPU, two players, or the title's demo of two CPUs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Mode {
    Solo,
    Versus,
    Demo,
}

/// Where a round is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Phase {
    /// Round one only: the brawlers' entrances and lines.
    Intro,
    /// "Round one!" and "Fight!".
    Call,
    Fighting,
}

/// Ticks the title waits before its demo starts.
pub const DEMO_AFTER: u32 = 60 * 15;
/// When the round call's "Fight!" comes and when the fight starts, for a usual and a final round.
const CALL: [u32; 2] = [80, 130];
const START: [u32; 2] = [110, 160];
/// When the second brawler's line starts in the intro, and when the intro ends.
const SECOND_LINE: u32 = 170;
const INTRO: u32 = 340;

/// A finished round: everything needed to play it again, and the hash it ended on.
#[derive(Clone, Debug, Serialize)]
pub struct Recording {
    pub round: u32,
    pub fight: Fight,
    /// Two packed [`Pad`]s per tick.
    pub pads: Vec<u8>,
    pub hash: String,
}

/// The last round playing again from its recording.
#[derive(Clone, Debug, Serialize)]
pub struct Replay {
    pub fight: Fight,
    pub at: usize,
    /// Once every tick has played: whether it reached the recorded hash.
    pub matched: Option<bool>,
}

/// A best of three.
#[derive(Clone, Debug, Serialize)]
pub struct Match {
    pub brawlers: [Brawler; 2],
    pub stage: Stage,
    pub cpus: [Option<Cpu>; 2],
    pub round: u32,
    pub wins: [u32; 2],
    pub phase: Phase,
    /// Ticks into the phase.
    pub t: u32,
    pub fight: Fight,
    /// The round as it started, for its recording.
    pub start: Fight,
    /// The fight's ticks so far as recorded pads, and the tick its outcome was called on.
    pub pads: Vec<u8>,
    pub called: Option<u32>,
    pub winner: Option<usize>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BrawlState {
    pub effects: Effects,
    pub seed: u32,
    pub screen: Screen,
    pub mode: Mode,
    /// Ticks on this screen, and in all.
    pub t: u32,
    pub tick: u32,
    /// The title's choice: 0 one player, 1 two players.
    pub choice: usize,
    pub cursor: [usize; 2],
    pub picked: [Option<Brawler>; 2],
    pub stage: usize,
    pub stage_picked: bool,
    pub matches: u32,
    pub game: Option<Match>,
    pub last: Option<Recording>,
    pub replay: Option<Replay>,
    pub edges: ButtonEdges,
    /// The tick an effect was last switched, so the switches show for a moment.
    pub toggled: Option<u32>,
    pub axes: [[i8; 2]; 2],
    pub moved: [[i8; 2]; 2],
}

fn confirm(edges: &ButtonEdges, p: usize) -> bool {
    edges.pressed(p, buttons::ACTION) || edges.pressed(p, buttons::START)
}

fn back(edges: &ButtonEdges, p: usize) -> bool {
    edges.pressed(p, buttons::SECONDARY) || edges.pressed(p, buttons::BACK)
}

impl BrawlState {
    pub fn new(effects: Effects, seed: u32) -> BrawlState {
        BrawlState {
            effects,
            seed,
            screen: Screen::Title,
            mode: Mode::Solo,
            t: 0,
            tick: 0,
            choice: 0,
            cursor: [0, 1],
            picked: [None; 2],
            stage: 0,
            stage_picked: false,
            matches: 0,
            game: None,
            last: None,
            replay: None,
            edges: ButtonEdges::default(),
            toggled: None,
            axes: [[0; 2]; 2],
            moved: [[0; 2]; 2],
        }
    }

    fn go(&mut self, screen: Screen) {
        self.screen = screen;
        self.t = 0;
    }

    /// Whether player `p` (or, alone against the CPU, either player) pressed confirm.
    fn any(&self, f: fn(&ButtonEdges, usize) -> bool) -> bool {
        f(&self.edges, 0) || f(&self.edges, 1)
    }

    /// One tick of the whole game.
    pub fn tick(&mut self, inputs: &Inputs, ctx: &mut TickCtx) {
        self.edges.update(inputs);
        for p in 0..2 {
            let axis = inputs.players[p].clamped().axis;
            let was = self.axes[p];
            self.moved[p] = [0, 1].map(|i| if axis[i] != was[i] { axis[i] } else { 0 });
            self.axes[p] = axis;
        }
        for (n, button) in super::effects::SWITCHES.into_iter().enumerate() {
            if self.edges.pressed(2, button) {
                self.effects.toggle(n);
                self.toggled = Some(self.tick);
            }
        }
        if self.edges.pressed(3, buttons::ACTION) {
            let all = self.effects == Effects::ALL;
            self.effects = if all {
                self.toggled = Some(self.tick);
                Effects::default()
            } else {
                Effects::ALL
            };
        }
        if self.tick == 0 {
            ctx.emit("music_title", 0, 0);
        }
        self.tick += 1;
        self.t += 1;
        match self.screen {
            Screen::Title => self.title(ctx),
            Screen::Select => self.select(ctx),
            Screen::Stages => self.stages(ctx),
            Screen::Match => self.play(inputs, ctx),
            Screen::Victory => self.victory(ctx),
        }
    }

    fn title(&mut self, ctx: &mut TickCtx) {
        if self.t == 30 {
            ctx.emit("ann_knockabout", 0, 0);
        }
        let step = self.moved[0][1] + self.moved[1][1];
        if step != 0 {
            self.choice = usize::from(step < 0);
            self.t = self.t.max(31);
            ctx.emit("menu_move", 0, 0);
        }
        if self.any(confirm) {
            self.mode = if self.choice == 0 {
                Mode::Solo
            } else {
                Mode::Versus
            };
            self.picked = [None; 2];
            ctx.emit("menu_select", 0, 0);
            ctx.emit("ann_choose_your_brawler", 0, 0);
            self.go(Screen::Select);
        } else if self.t >= DEMO_AFTER {
            self.mode = Mode::Demo;
            let roll = |n| rand(self.seed, self.matches, n, 1) as usize;
            self.picked = [
                Some(Brawler::ALL[roll(0) % 4]),
                Some(Brawler::ALL[roll(1) % 4]),
            ];
            self.stage = roll(2) % 2;
            self.start_match(ctx);
        }
    }

    fn select(&mut self, ctx: &mut TickCtx) {
        let solo = self.mode == Mode::Solo;
        for p in 0..2 {
            let moved = if solo {
                self.moved[0][0] + self.moved[1][0]
            } else {
                self.moved[p][0]
            };
            let mine = !solo || p == 0;
            if mine && self.picked[p].is_none() && moved != 0 {
                self.cursor[p] =
                    (self.cursor[p] as i32 + i32::from(moved.signum())).rem_euclid(4) as usize;
                ctx.emit("menu_move", p as u32, 0);
            }
            let pressed = if solo {
                self.any(confirm)
            } else {
                confirm(&self.edges, p)
            };
            if mine && self.picked[p].is_none() && pressed {
                let b = Brawler::ALL[self.cursor[p]];
                self.picked[p] = Some(b);
                self.t = 0;
                ctx.emit("menu_select", p as u32, 0);
                ctx.emit(sounds::called(b), p as u32, 0);
            }
        }
        if solo && self.picked[0].is_some() && self.picked[1].is_none() {
            // The CPU's pick spins through the roster, then lands.
            if self.t.is_multiple_of(4) {
                self.cursor[1] = (self.cursor[1] + 1) % 4;
            }
            if self.t == 48 {
                let b = Brawler::ALL[rand(self.seed, self.matches, 7, 2) as usize % 4];
                self.cursor[1] = b as usize;
                self.picked[1] = Some(b);
                self.t = 0;
                ctx.emit(sounds::called(b), 1, 0);
            }
        }
        let backing = if solo {
            self.any(back)
        } else {
            back(&self.edges, 0) || back(&self.edges, 1)
        };
        if backing {
            let p = usize::from(!solo && back(&self.edges, 1));
            if self.picked == [None; 2] {
                self.go(Screen::Title);
            } else if self.picked[p].is_some() {
                self.picked[p] = None;
                if solo {
                    self.picked = [None; 2];
                }
            }
        } else if self.picked.iter().all(Option::is_some) && self.t >= 70 {
            self.stage_picked = false;
            self.go(Screen::Stages);
        }
    }

    fn stages(&mut self, ctx: &mut TickCtx) {
        if !self.stage_picked {
            let moved = self.moved[0][0] + self.moved[1][0];
            if moved != 0 {
                self.stage = 1 - self.stage;
                ctx.emit("menu_move", 0, 0);
            }
            if self.any(confirm) {
                self.stage_picked = true;
                self.t = 0;
                ctx.emit("menu_select", 0, 0);
                ctx.emit(sounds::stage(Stage::ALL[self.stage]), 0, 0);
            } else if self.any(back) {
                self.picked = [None; 2];
                self.go(Screen::Select);
            }
        } else if self.t >= 100 {
            self.start_match(ctx);
        }
    }

    /// Round `round` of the current match, with the rules the effect switches give now.
    fn new_fight(&self, round: u32, brawlers: [Brawler; 2], wins: [u32; 2]) -> Fight {
        let seed = rand(self.seed, self.matches, round, 3);
        Fight::new(self.effects.rules(), seed, brawlers, wins.map(|w| w == 1))
    }

    fn start_match(&mut self, ctx: &mut TickCtx) {
        self.matches += 1;
        let brawlers = self.picked.map(|p| p.unwrap_or_default());
        let level = Level::NORMAL;
        let cpus = match self.mode {
            Mode::Solo => [None, Some(Cpu::new(1, level))],
            Mode::Versus => [None, None],
            Mode::Demo => [Some(Cpu::new(0, level)), Some(Cpu::new(1, level))],
        };
        let stage = Stage::ALL[self.stage];
        let fight = self.new_fight(1, brawlers, [0; 2]);
        self.game = Some(Match {
            brawlers,
            stage,
            cpus,
            round: 1,
            wins: [0; 2],
            phase: Phase::Intro,
            t: 0,
            start: fight.clone(),
            fight,
            pads: Vec::new(),
            called: None,
            winner: None,
        });
        self.last = None;
        ctx.emit(sounds::music(stage), 0, 0);
        self.go(Screen::Match);
    }

    fn play(&mut self, inputs: &Inputs, ctx: &mut TickCtx) {
        let skip = self.any(confirm);
        let demo = self.mode == Mode::Demo;
        if demo && (skip || self.edges.pressed(0, buttons::SECONDARY)) {
            ctx.emit("music_title", 0, 0);
            self.go(Screen::Title);
            return;
        }
        let Some(m) = &mut self.game else {
            return;
        };
        if self.t == 1 {
            ctx.emit("crowd_loop", 0, 0);
        }
        m.t += 1;
        let last = m.wins == [1, 1] || m.round >= 3;
        let (call, start) = (CALL[usize::from(last)], START[usize::from(last)]);
        match m.phase {
            Phase::Intro => {
                for (n, at) in [(0, 1), (1, SECOND_LINE)] {
                    if m.t == at {
                        let b = m.brawlers[n];
                        ctx.emit(sounds::voice(b, Line::Intro), n as u32, 0);
                        if b == Brawler::Clank {
                            ctx.emit("clank_ratchet", n as u32, 0);
                        }
                    }
                }
                if m.t >= INTRO || (skip && m.t > 20) {
                    m.phase = Phase::Call;
                    m.t = 0;
                }
            }
            Phase::Call => {
                if m.t == 1 {
                    ctx.emit(sounds::round(m.round, last), m.round, 0);
                }
                if m.t == call {
                    ctx.emit("ann_fight", 0, 0);
                    ctx.emit("bell", 0, 0);
                }
                if m.t >= start {
                    m.phase = Phase::Fighting;
                    m.t = 0;
                }
            }
            Phase::Fighting => {
                let mut pads = [0, 1].map(|p| Pad::from_input(inputs.players[p]));
                if self.mode == Mode::Solo {
                    pads[0] = pads[0].or(pads[1]);
                }
                for (pad, cpu) in pads.iter_mut().zip(&mut m.cpus) {
                    if let Some(cpu) = cpu {
                        *pad = cpu.think(&m.fight);
                    }
                }
                m.pads.extend(pads.map(Pad::pack));
                m.fight.step(pads);
                for cue in &m.fight.cues {
                    ctx.emit(sounds::cue(*cue), 0, 0);
                }
                if let (Some(outcome), None) = (m.fight.outcome, m.called) {
                    m.called = Some(m.t);
                    call_outcome(outcome, ctx);
                }
                if m.called.is_some_and(|at| m.t == at + 80)
                    && m.fight.outcome.is_some_and(|o| o.perfect)
                {
                    ctx.emit("ann_perfect", 0, 0);
                }
                if m.fight.over {
                    self.end_round(ctx);
                }
            }
        }
    }

    /// Records the round, scores it, and starts the next round or the victory screen.
    fn end_round(&mut self, ctx: &mut TickCtx) {
        let Some(m) = &mut self.game else {
            return;
        };
        let start = m.start.clone();
        let hash = m.fight.round_hash().to_hex();
        let pads = std::mem::take(&mut m.pads);
        self.last = Some(Recording {
            round: m.round,
            fight: start,
            pads,
            hash,
        });
        let Some(m) = &mut self.game else {
            return;
        };
        if let Some(w) = m.fight.outcome.and_then(|o| o.winner) {
            m.wins[w] += 1;
        }
        if let Some(w) = (0..2).find(|&w| m.wins[w] >= 2) {
            m.winner = Some(w);
            ctx.emit("victory", 0, 0);
            self.go(Screen::Victory);
            return;
        }
        m.round += 1;
        let (round, brawlers, wins) = (m.round, m.brawlers, m.wins);
        let fight = self.new_fight(round, brawlers, wins);
        let Some(m) = &mut self.game else {
            return;
        };
        m.start = fight.clone();
        m.fight = fight;
        m.phase = Phase::Call;
        m.t = 0;
        m.called = None;
    }

    fn victory(&mut self, ctx: &mut TickCtx) {
        if self.replay.is_some() {
            self.replay_tick();
            if self.replay.as_ref().is_some_and(|r| r.matched.is_some()) && self.any(confirm) {
                self.replay = None;
            }
            return;
        }
        let Some(m) = &self.game else {
            return;
        };
        let winner = m.winner.map(|w| m.brawlers[w]).unwrap_or_default();
        if self.t == 30 {
            ctx.emit(sounds::wins(winner), 0, 0);
        }
        if self.t == 150 {
            ctx.emit(sounds::voice(winner, Line::Win), 0, 0);
        }
        let demo_over = self.mode == Mode::Demo && (self.t >= 600 || self.any(confirm));
        if demo_over {
            ctx.emit("music_title", 0, 0);
            self.go(Screen::Title);
        } else if self.mode != Mode::Demo && self.edges.pressed(0, buttons::INTERACT) {
            if let Some(last) = &self.last {
                self.replay = Some(Replay {
                    fight: last.fight.clone(),
                    at: 0,
                    matched: None,
                });
            }
        } else if self.mode != Mode::Demo && self.t > 60 && self.any(confirm) {
            self.picked = [None; 2];
            ctx.emit("menu_select", 0, 0);
            ctx.emit("music_title", 0, 0);
            self.go(Screen::Select);
        } else if self.mode != Mode::Demo && self.t > 60 && self.any(back) {
            ctx.emit("music_title", 0, 0);
            self.go(Screen::Title);
        }
    }

    /// One tick of the replay: the next recorded pads, and the verdict after the last.
    fn replay_tick(&mut self) {
        let (Some(last), Some(replay)) = (&self.last, &mut self.replay) else {
            return;
        };
        if let Some(pair) = last.pads.get(2 * replay.at..2 * replay.at + 2) {
            replay
                .fight
                .step([Pad::unpack(pair[0]), Pad::unpack(pair[1])]);
            replay.at += 1;
        }
        if 2 * replay.at >= last.pads.len() && replay.matched.is_none() {
            replay.matched = Some(replay.fight.round_hash().to_hex() == last.hash);
        }
    }

    /// The round on show: the replay while one runs, otherwise the match's.
    pub fn shown(&self) -> Option<&Fight> {
        match (&self.replay, &self.game) {
            (Some(r), _) => Some(&r.fight),
            (None, Some(m)) => Some(&m.fight),
            _ => None,
        }
    }
}

fn call_outcome(outcome: Outcome, ctx: &mut TickCtx) {
    if !outcome.ko {
        return;
    }
    let call = if outcome.winner.is_some() {
        "ann_knockout"
    } else {
        "ann_double_knockout"
    };
    ctx.emit(call, 0, 0);
    ctx.emit("crowd_cheer", 0, 0);
}

impl HashState for BrawlState {
    fn hash(&self, h: &mut StateHasher) {
        for n in 0..super::effects::EFFECT_NAMES.len() {
            h.write(&self.effects.get(n));
        }
        h.write(&(self.screen as u8, self.mode as u8, self.choice, self.cursor));
        for v in [self.seed, self.t, self.tick, self.matches] {
            h.write_u32(v);
        }
        h.write(&(
            self.picked.map(|p| p.map(|b| b as u8)),
            self.stage,
            self.stage_picked,
        ));
        if let Some(m) = &self.game {
            h.write(&(m.brawlers.map(|b| b as u8), m.stage as u8, m.round, m.wins));
            h.write(&(m.phase as u8, m.t, &m.pads, m.called));
            h.write(&m.winner);
            m.fight.hash(h);
            for cpu in m.cpus.iter().flatten() {
                h.write(&(cpu.until, cpu.aim, cpu.streak, cpu.last.pack()));
                h.write_u32(cpu.foe_hp);
                h.write(&format!("{:?}", cpu.plan));
            }
        }
        if let Some(last) = &self.last {
            h.write(&(last.round, &last.pads, &last.hash));
        }
        if let Some(r) = &self.replay {
            h.write(&(r.at, r.matched));
            r.fight.hash(h);
        }
        self.edges.hash_into(h);
        h.write(&(self.axes, self.moved, self.toggled));
    }
}
