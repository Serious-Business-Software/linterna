//! Juice lab's labels on the 1280 by 720 screen: a row of effect switches with their keys at the top, and the
//! round's status and the controls at the bottom.

use super::{EFFECT_NAMES, Effects, JuiceState};
use linterna::game::FillShape;
use linterna::game::text::{Align, FontId};
use linterna::prelude::*;

const ID: u32 = 50_000;
const LAYER: i8 = 20;
const CHIP_W: i32 = 170;
const CHIP_GAP: i32 = 8;
const ON: Rgba = Rgba::rgb(84, 206, 138);
const OFF: Rgba = Rgba::rgb(42, 46, 70);

/// The keys, as the bottom line shows them.
pub const KEYS: &str = "Move: WASD or arrows    Punch: Space or J    Effects: 1 to 7, 0 for all    New round: Enter    Replay: R";

fn screen(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn text(
    out: &mut DrawList,
    id: u32,
    (x, y): (i32, i32),
    px: u16,
    color: Color,
    align: Align,
    text: String,
) {
    let item = DrawItem::Text {
        pos: screen(x, y),
        text,
        font: FontId::DEFAULT,
        px,
        color,
        align,
        max_width: None,
        layer: LAYER,
    };
    out.push_in(Space::Screen, ID + id, false, item);
}

/// The texts on the screen, in draw order: for tests and captions.
pub fn lines(state: &JuiceState) -> Vec<String> {
    let mut out = DrawList::default();
    draw(state, &mut out);
    out.items()
        .iter()
        .filter_map(|(_, _, item)| match item {
            DrawItem::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

pub fn draw(state: &JuiceState, out: &mut DrawList) {
    let white = Color::White;
    text(out, 0, (28, 8), 32, white, Align::Left, "Juice lab".into());
    let hint = "Every effect starts off. Switch them on one at a time.";
    text(
        out,
        1,
        (1252, 18),
        16,
        Color::Gray,
        Align::Right,
        hint.into(),
    );
    let left = (1280 - 7 * CHIP_W - 6 * CHIP_GAP) / 2;
    for (n, name) in EFFECT_NAMES.into_iter().enumerate() {
        let on = state.effects.get(n);
        let x = left + n as i32 * (CHIP_W + CHIP_GAP) + CHIP_W / 2;
        let chip = DrawItem::Fill {
            center: screen(x, 64),
            half: Vec2Fx::new(Fx::from_int(CHIP_W / 2), Fx::from_int(16)),
            shape: FillShape::Rect,
            color: if on { ON } else { OFF },
            layer: LAYER - 1,
        };
        out.push_in(Space::Screen, ID + 10 + n as u32, false, chip);
        let (color, label) = if on {
            (Color::Black, "on")
        } else {
            (Color::Gray, "off")
        };
        let label = format!("{}  {name}  {label}", n + 1);
        text(out, 20 + n as u32, (x, 55), 16, color, Align::Center, label);
        if Effects::is_rule(n) && state.replay.is_none() && pending(state, n) {
            text(
                out,
                30 + n as u32,
                (x, 82),
                12,
                Color::Yellow,
                Align::Center,
                "next round".into(),
            );
        }
    }
    let (status, color) = status(state);
    text(out, 40, (640, 632), 24, color, Align::Center, status);
    text(
        out,
        41,
        (640, 680),
        16,
        Color::Gray,
        Align::Center,
        KEYS.into(),
    );
}

/// Whether a rule switch differs from the round being played, so it applies from the next one.
fn pending(state: &JuiceState, n: usize) -> bool {
    let rules = state.arena.rules;
    let current = if n == 0 {
        rules.hit_stop
    } else {
        rules.slow_motion
    };
    state.effects.get(n) != current
}

fn status(state: &JuiceState) -> (String, Color) {
    let arena = &state.arena;
    if let (Some(replay), Some(last)) = (state.replay, &state.last) {
        return match replay.matched {
            None => {
                let of = last.pads.len();
                (
                    format!("Replaying round {}: tick {} of {of}", last.round, replay.at),
                    Color::Cyan,
                )
            }
            Some(true) => (
                format!("Replay reached the recorded hash {}: a match", last.hash),
                Color::Green,
            ),
            Some(false) => (
                format!(
                    "Replay ended on {}, not {}",
                    arena.round_hash().to_hex(),
                    last.hash
                ),
                Color::Red,
            ),
        };
    }
    if arena.over {
        let hash = arena.round_hash().to_hex();
        return (
            format!(
                "Round {} over, hash {hash}. Enter: next round. R: replay it.",
                state.round
            ),
            Color::Yellow,
        );
    }
    let knocked = arena.bots.len() - arena.standing();
    (
        format!(
            "Round {}    Knockouts {knocked} of {}",
            state.round,
            arena.bots.len()
        ),
        Color::White,
    )
}
