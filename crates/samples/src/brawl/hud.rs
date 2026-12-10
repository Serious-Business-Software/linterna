//! Everything on the 1280 by 720 screen: the title's logo and menu, the brawler and stage select, the fight's health
//! bars, round pips, VS badge and clock, the announcer's banners, the victory screen, the replay's verdict and the
//! effect switches.

use super::fight::{Fight, MAX_HP};
use super::flow::{BrawlState, Mode, Phase, Screen};
use super::roster::{Brawler, Slice, Stage, hud};
use crate::juice::EFFECT_NAMES;
use crate::sprites;
use linterna::game::text::{Align, FontId};
use linterna::game::{FillShape, SourceRect, SpriteId, TextEffect};
use linterna::prelude::*;

const ID: u32 = 60_000;
const LAYER: i8 = 20;
const SCALE: i32 = 3;
const NIGHT: Rgba = Rgba::new(12, 10, 28, 200);
const GOLD: Rgba = Rgba::rgb(246, 196, 92);
const ROSE: Rgba = Rgba::rgb(228, 92, 92);
const GHOST: Rgba = Rgba::rgb(255, 236, 220);
const P1: Rgba = Rgba::rgb(92, 196, 236);
const P2: Rgba = Rgba::rgb(240, 120, 84);

/// The keys, as the title shows them.
pub const KEYS: &str = "Player 1: WASD to move, F to jab, G for a heavy    Player 2: arrows, K and L    Effects: 1 to 7";

/// What each brawler says when they win, as the subtitle under the victory banner.
pub fn quote(b: Brawler) -> &'static str {
    [
        "\"No hard feelings, friend. Up you get.\"",
        "\"Too slow! Gotta ride!\"",
        "\"Champ's still the champ.\"",
        "\"Most satisfactory. Tea, anyone?\"",
    ][b as usize]
}

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

struct Ui<'a> {
    out: &'a mut DrawList,
    next: u32,
    tick: u32,
}

impl Ui<'_> {
    fn id(&mut self) -> u32 {
        self.next += 1;
        ID + self.next
    }

    fn text(
        &mut self,
        (x, y): (i32, i32),
        px: u16,
        color: Color,
        align: Align,
        text: impl Into<String>,
    ) {
        let id = self.id();
        let item = styled((x, y), px, color, align, text.into());
        self.out.push_in(Space::Screen, id, true, item);
    }

    /// Centred text that blinks, half a second on and half off, unless `steady`: on the off ticks it is left out, and
    /// since its draw id is keyed by its text, no other item's id moves.
    fn blink(&mut self, at: (i32, i32), px: u16, color: Color, text: &'static str, steady: bool) {
        if steady || blink_on(self.tick) {
            let id = DrawIds::keyed(&format!("knockabout/hud/{text}"));
            let item = styled(at, px, color, Align::Center, text.to_string());
            self.out.push_in(Space::Screen, id, true, item);
        }
    }

    /// A filled box by its top left corner and size.
    fn fill(&mut self, (x, y): (i32, i32), (w, h): (i32, i32), color: Rgba) {
        let item = DrawItem::Fill {
            center: WorldPos::from_units(
                Fx::from_int(x) + Fx::ratio(w, 2),
                Fx::from_int(y) + Fx::ratio(h, 2),
            ),
            half: Vec2Fx::new(Fx::ratio(w, 2), Fx::ratio(h, 2)),
            shape: FillShape::Rect,
            color,
            layer: LAYER,
        };
        let id = self.id();
        self.out.push_in(Space::Screen, id, true, item);
    }

    /// Frame `frame` of `sprite` (or `source` of it) at `scale`, by its top left corner.
    fn image(
        &mut self,
        sprite: SpriteId,
        source: Option<Slice>,
        (x, y): (i32, i32),
        scale: i32,
        flip: bool,
    ) {
        let [sw, sh] = match source {
            Some([_, _, w, h]) => [i32::from(w), i32::from(h)],
            None => size(sprite),
        };
        let (w, h) = (sw * scale, sh * scale);
        let center = WorldPos::from_units(
            Fx::from_int(x) + Fx::ratio(w, 2),
            Fx::from_int(y) + Fx::ratio(h, 2),
        );
        let half = Vec2Fx::new(Fx::ratio(w, 2), Fx::ratio(h, 2));
        let item = match source {
            Some([sx, sy, sw, sh]) => DrawItem::SpriteRect {
                center,
                half,
                sprite,
                frame: 0,
                source: SourceRect::new(sx, sy, sw, sh),
                flip_x: flip,
                tint: Color::White,
                layer: LAYER,
            },
            None => crate::sprite(center, half, sprite, 0, flip, LAYER),
        };
        let id = self.id();
        self.out.push_in(Space::Screen, id, true, item);
    }
}

/// Outlined screen text with its top at `(x, y)`.
fn styled((x, y): (i32, i32), px: u16, color: Color, align: Align, text: String) -> DrawItem {
    DrawItem::StyledText {
        pos: pos(x, y),
        text,
        font: FontId::DEFAULT,
        px,
        color,
        align,
        max_width: None,
        layer: LAYER + 1,
        effect: TextEffect::Outline {
            color: Color::Black,
            width: if px >= 40 { 3 } else { 2 },
        },
    }
}

/// An image's pixel size.
fn size(sprite: SpriteId) -> [i32; 2] {
    match sprite {
        s if s == sprites::LOGO => [256, 64],
        s if s == sprites::HUD => [288, 48],
        _ => [48, 48],
    }
}

/// Whether blinking text shows on `tick`: half a second on, half a second off. Hidden blinking text is left out; its
/// draw id is keyed, so nothing else on the screen moves.
pub fn blink_on(tick: u32) -> bool {
    (tick / 30).is_multiple_of(2)
}

/// The texts on the screen, in draw order: for tests and captions.
pub fn lines(state: &BrawlState) -> Vec<String> {
    let mut out = DrawList::default();
    draw(state, &mut out);
    let text = |item: &DrawItem| match item {
        DrawItem::Text { text, .. } | DrawItem::StyledText { text, .. } => Some(text.clone()),
        _ => None,
    };
    out.items()
        .iter()
        .filter_map(|(_, _, item)| text(item))
        .collect()
}

pub fn draw(state: &BrawlState, out: &mut DrawList) {
    let mut ui = Ui {
        out,
        next: 0,
        tick: state.tick,
    };
    match state.screen {
        Screen::Title => title(state, &mut ui),
        Screen::Select => select(state, &mut ui),
        Screen::Stages => stages(state, &mut ui),
        Screen::Match | Screen::Victory => {
            if let Some(fight) = state.shown() {
                bars(state, fight, &mut ui);
            }
            if state.replay.is_some() {
                replay(state, &mut ui);
            } else if state.screen == Screen::Match {
                banners(state, &mut ui);
            } else {
                victory(state, &mut ui);
            }
        }
    }
    let recent = state.toggled.is_some_and(|t| state.tick < t + 150);
    if matches!(
        state.screen,
        Screen::Title | Screen::Select | Screen::Stages
    ) || recent
    {
        switches(state, &mut ui);
    }
}

fn title(state: &BrawlState, ui: &mut Ui) {
    ui.fill((0, 0), (1280, 720), Rgba::new(8, 6, 24, 70));
    ui.image(sprites::LOGO, None, (640 - 384, 70), 3, false);
    ui.fill((390, 322), (500, 150), NIGHT);
    for (n, label) in ["1 PLAYER VS CPU", "2 PLAYERS"].into_iter().enumerate() {
        let on = state.choice == n;
        let label = if on {
            format!("> {label} <")
        } else {
            label.to_string()
        };
        let color = if on { Color::Yellow } else { Color::Gray };
        ui.text((640, 340 + 56 * n as i32), 40, color, Align::Center, label);
    }
    ui.blink((640, 492), 24, Color::White, "PRESS ENTER", false);
    ui.text((640, 640), 16, Color::Gray, Align::Center, KEYS);
}

fn select(state: &BrawlState, ui: &mut Ui) {
    ui.fill((0, 0), (1280, 720), Rgba::new(8, 6, 24, 110));
    ui.text(
        (640, 24),
        48,
        Color::Yellow,
        Align::Center,
        "CHOOSE YOUR BRAWLER",
    );
    let solo = state.mode == Mode::Solo;
    let left = (1280 - (4 * 144 + 3 * 28)) / 2;
    for (n, b) in Brawler::ALL.into_iter().enumerate() {
        let x = left + n as i32 * (144 + 28);
        for p in [1, 0] {
            if state.cursor[p] == n {
                let grow = 8 + 6 * p as i32;
                let color = if p == 0 { P1 } else { P2 };
                ui.fill(
                    (x - grow, 118 - grow),
                    (144 + 2 * grow, 144 + 2 * grow),
                    color,
                );
                let label = if p == 0 {
                    "P1"
                } else if solo {
                    "CPU"
                } else {
                    "P2"
                };
                let lx = if p == 0 { x } else { x + 144 };
                let align = if p == 0 { Align::Left } else { Align::Right };
                ui.text(
                    (lx, 84),
                    20,
                    if p == 0 { Color::Cyan } else { Color::Orange },
                    align,
                    label,
                );
            }
        }
        ui.fill((x, 118), (144, 144), NIGHT);
        ui.image(b.portrait(), None, (x, 118), 3, false);
        ui.text((x + 72, 272), 24, Color::White, Align::Center, b.name());
    }
    for p in 0..2 {
        let b = state.picked[p].unwrap_or(Brawler::ALL[state.cursor[p]]);
        let (x, align) = if p == 0 {
            (256, Align::Left)
        } else {
            (1024, Align::Right)
        };
        ui.fill((if p == 0 { 236 } else { 654 }, 470), (390, 200), NIGHT);
        let name = if state.picked[p].is_some() {
            format!("{}!", b.name())
        } else {
            b.name().to_string()
        };
        ui.text(
            (x, 482),
            40,
            if p == 0 { Color::Cyan } else { Color::Orange },
            align,
            name,
        );
        let tagline = DrawItem::StyledText {
            pos: pos(if p == 0 { x } else { x - 350 }, 536),
            text: b.tagline().into(),
            font: FontId::DEFAULT,
            px: 16,
            color: Color::White,
            align: Align::Left,
            max_width: Some(Fx::from_int(350)),
            layer: LAYER + 1,
            effect: TextEffect::Shadow {
                color: Color::Black,
                offset: [1, 1],
            },
        };
        let id = ui.id();
        ui.out.push_in(Space::Screen, id, true, tagline);
        for (r, (label, value)) in ["POWER", "SPEED", "REACH"]
            .into_iter()
            .zip(b.ratings())
            .enumerate()
        {
            let y = 590 + 24 * r as i32;
            let bx = if p == 0 { x } else { x - 350 };
            ui.text((bx, y), 16, Color::Gray, Align::Left, label);
            for k in 0..5 {
                let color = if k < i32::from(value) {
                    GOLD
                } else {
                    Rgba::new(60, 56, 90, 255)
                };
                ui.fill((bx + 90 + 26 * k, y + 2), (20, 14), color);
            }
        }
    }
    ui.text(
        (640, 690),
        16,
        Color::Gray,
        Align::Center,
        "Move to choose, F or K to pick, G or L to change your mind",
    );
}

fn stages(state: &BrawlState, ui: &mut Ui) {
    ui.fill((0, 0), (1280, 720), Rgba::new(8, 6, 24, 150));
    ui.text(
        (640, 24),
        48,
        Color::Yellow,
        Align::Center,
        "CHOOSE THE STAGE",
    );
    for (n, stage) in Stage::ALL.into_iter().enumerate() {
        let x = 160 + 520 * n as i32;
        let on = state.stage == n;
        let border = if on {
            GOLD
        } else {
            Rgba::new(70, 66, 100, 255)
        };
        ui.fill((x - 8, 162), (496, 286), border);
        for layer in stage.layers() {
            ui.image(layer, Some([0, 0, 480, 270]), (x, 170), 1, false);
        }
        if !on {
            ui.fill((x, 170), (480, 270), Rgba::new(8, 6, 24, 140));
        }
        let color = if on { Color::Yellow } else { Color::Gray };
        ui.text((x + 240, 466), 32, color, Align::Center, stage.name());
    }
    if state.stage_picked {
        let name = format!("{}!", Stage::ALL[state.stage].name());
        ui.text((640, 560), 64, Color::White, Align::Center, name);
    } else {
        ui.text(
            (640, 600),
            16,
            Color::Gray,
            Align::Center,
            "Left or right to choose, F to fight here, G to go back",
        );
    }
}

/// Both health bars with their trailing damage, the names, round pips, the VS badge and the clock.
fn bars(state: &BrawlState, fight: &Fight, ui: &mut Ui) {
    let Some(m) = &state.game else {
        return;
    };
    for side in 0..2 {
        let f = &fight.fighters[side];
        let right = side == 1;
        let x = if right { 1280 - 24 - 116 * SCALE } else { 24 };
        let frame = if right {
            hud::HEALTH_RIGHT
        } else {
            hud::HEALTH_LEFT
        };
        let fill = if right {
            hud::FILL_RIGHT
        } else {
            hud::FILL_LEFT
        };
        let fx = x + (i32::from(fill[0]) - i32::from(frame[0])) * SCALE;
        let fy = 20 + (i32::from(fill[1]) - i32::from(frame[1])) * SCALE;
        let (fw, fh) = (i32::from(fill[2]) * SCALE, i32::from(fill[3]) * SCALE);
        ui.fill((fx, fy), (fw, fh), Rgba::new(30, 20, 40, 255));
        let width = |hp: u32| fw * hp.min(MAX_HP) as i32 / MAX_HP as i32;
        let (shown, now) = (width(f.shown.max(f.hp)), width(f.hp));
        let anchor = |w: i32| if right { fx + fw - w } else { fx };
        ui.fill((anchor(shown), fy), (shown, fh), GHOST);
        let color = if f.hp * 4 <= MAX_HP { ROSE } else { GOLD };
        ui.fill((anchor(now), fy), (now, fh), color);
        ui.fill(
            (anchor(now), fy),
            (now, SCALE),
            Rgba::new(255, 255, 255, 90),
        );
        ui.image(sprites::HUD, Some(frame), (x, 20), SCALE, false);
        let name_x = if right { 1280 - 40 } else { 40 };
        let align = if right { Align::Right } else { Align::Left };
        ui.text((name_x, 84), 24, Color::White, align, f.brawler.name());
        let who = match (state.mode, side) {
            (Mode::Demo, _) | (Mode::Solo, 1) => "CPU",
            (_, 0) => "P1",
            _ => "P2",
        };
        let who_x = if right {
            name_x - 18 * f.brawler.name().len() as i32 - 20
        } else {
            name_x + 18 * f.brawler.name().len() as i32 + 20
        };
        ui.text(
            (who_x, 90),
            16,
            if right { Color::Orange } else { Color::Cyan },
            align,
            who,
        );
        for k in 0..2u32 {
            let won = m.wins[side] > k;
            let slice = match (right, won) {
                (false, true) => hud::PIP_LEFT_WON,
                (false, false) => hud::PIP_LEFT_EMPTY,
                (true, true) => hud::PIP_RIGHT_WON,
                (true, false) => hud::PIP_RIGHT_EMPTY,
            };
            let px = if right {
                1280 - 40 - 27 - 34 * k as i32
            } else {
                40 + 34 * k as i32
            };
            ui.image(sprites::HUD, Some(slice), (px, 122), SCALE, false);
        }
    }
    ui.image(sprites::HUD, Some(hud::VS), (640 - 58, 8), SCALE, false);
    if state.screen == Screen::Victory && state.replay.is_none() {
        return;
    }
    let seconds = fight.time_left().div_ceil(60);
    let color = if seconds <= 10 {
        Color::Red
    } else {
        Color::White
    };
    ui.text((640, 124), 40, color, Align::Center, seconds.to_string());
}

/// The announcer's words on screen: the intro card, the round call, "FIGHT!", the knockout and the clock.
fn banners(state: &BrawlState, ui: &mut Ui) {
    let Some(m) = &state.game else {
        return;
    };
    let last = m.wins == [1, 1] || m.round >= 3;
    let big = |ui: &mut Ui, text: &str, color: Color| {
        ui.text((640, 270), 64, color, Align::Center, text.to_string())
    };
    match m.phase {
        Phase::Intro => {
            ui.fill((0, 178), (1280, 128), NIGHT);
            for side in 0..2 {
                let b = m.brawlers[side];
                let right = side == 1;
                ui.image(
                    b.portrait(),
                    None,
                    (if right { 1280 - 40 - 96 } else { 40 }, 194),
                    2,
                    right,
                );
                let x = if right { 1280 - 156 } else { 156 };
                let align = if right { Align::Right } else { Align::Left };
                ui.text(
                    (x, 202),
                    40,
                    if right { Color::Orange } else { Color::Cyan },
                    align,
                    b.name(),
                );
                ui.text((x, 254), 16, Color::White, align, b.tagline());
            }
            ui.image(sprites::HUD, Some(hud::VS), (640 - 39, 204), 2, false);
            ui.text((640, 330), 32, Color::White, Align::Center, m.stage.name());
        }
        Phase::Call => {
            let call = if last {
                "FINAL ROUND".to_string()
            } else {
                format!("ROUND {}", m.round)
            };
            let fight_at = if last { 130 } else { 80 };
            if m.t < fight_at {
                big(ui, &call, Color::Yellow);
            } else {
                big(ui, "FIGHT!", Color::Orange);
            }
        }
        Phase::Fighting => {
            if m.t < 30 && m.fight.outcome.is_none() {
                big(ui, "FIGHT!", Color::Orange);
            }
            if let (Some(o), Some(at)) = (m.fight.outcome, m.called) {
                let since = m.t - at;
                let (text, color) = match (o.ko, o.winner) {
                    (true, Some(_)) => ("K.O.!", Color::Red),
                    (true, None) => ("DOUBLE K.O.!", Color::Red),
                    (false, Some(_)) => ("TIME!", Color::Yellow),
                    (false, None) => ("DRAW", Color::Yellow),
                };
                big(ui, text, color);
                if o.perfect && since >= 80 {
                    ui.text((640, 350), 40, Color::Cyan, Align::Center, "PERFECT!");
                }
                if let Some(w) = o.winner.filter(|_| since >= 50) {
                    let name = format!("{} takes the round", m.brawlers[w].name());
                    ui.text((640, 404), 24, Color::White, Align::Center, name);
                }
            }
        }
    }
}

fn victory(state: &BrawlState, ui: &mut Ui) {
    let Some(m) = &state.game else {
        return;
    };
    let Some(w) = m.winner else {
        return;
    };
    let b = m.brawlers[w];
    ui.text(
        (640, 176),
        64,
        Color::Yellow,
        Align::Center,
        format!("{} WINS!", b.name()),
    );
    ui.text((640, 256), 24, Color::White, Align::Center, quote(b));
    ui.text(
        (640, 296),
        20,
        Color::Gray,
        Align::Center,
        format!("{} to {}", m.wins[w], m.wins[1 - w]),
    );
    if state.mode != Mode::Demo && state.t > 60 {
        ui.fill((0, 640), (1280, 64), NIGHT);
        let keys = "Enter: rematch    Backspace: title    R: replay the last round";
        ui.text((640, 660), 24, Color::White, Align::Center, keys);
    }
}

/// The replay's banner and its verdict against the recorded hash.
fn replay(state: &BrawlState, ui: &mut Ui) {
    let (Some(r), Some(last)) = (&state.replay, &state.last) else {
        return;
    };
    ui.fill((0, 640), (1280, 64), NIGHT);
    ui.blink((640, 180), 40, Color::Cyan, "REPLAY", r.matched.is_some());
    let (text, color) = match r.matched {
        None => (
            format!(
                "Round {} from its recorded pads: tick {} of {}",
                last.round,
                r.at,
                last.pads.len() / 2
            ),
            Color::Cyan,
        ),
        Some(true) => (
            format!(
                "Reached the recorded hash {}: a match. Enter to go on.",
                last.hash
            ),
            Color::Green,
        ),
        Some(false) => (
            format!(
                "Ended on {}, not {}",
                r.fight.round_hash().to_hex(),
                last.hash
            ),
            Color::Red,
        ),
    };
    ui.text((640, 660), 24, color, Align::Center, text);
}

/// The effect switches, small along the bottom.
fn switches(state: &BrawlState, ui: &mut Ui) {
    let y = if state.screen == Screen::Title {
        676
    } else {
        712
    };
    let x0 = 640 - 7 * 150 / 2;
    for (n, name) in EFFECT_NAMES.into_iter().enumerate() {
        let on = state.effects.get(n);
        let color = if on { Color::Green } else { Color::Dim };
        let label = format!("{} {name}", n + 1);
        ui.text(
            (x0 + 150 * n as i32 + 75, y - 8),
            12,
            color,
            Align::Center,
            label,
        );
    }
}
