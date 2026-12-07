//! What Popfall looks like: the walls, the ceiling block, the danger line, the balls, the launcher with its
//! aim guide and next ball, the level on the left and the score on the right.

use super::shot::{LAUNCHER, RADIUS, ROW_HEIGHT, WIDTH, ceiling, cell_center, direction};
use super::{DANGER_ROW, Grid, PopfallState};
use linterna::prelude::*;

/// The colour of each ball colour `1..=7`.
pub const PALETTE: [Color; 7] = [
    Color::Red,
    Color::Yellow,
    Color::Green,
    Color::Cyan,
    Color::Blue,
    Color::Purple,
    Color::Orange,
];

const BALL: Fx = Fx(Fx::ONE.raw() * 46 / 100);
const HALF: Fx = Fx(Fx::ONE.raw() / 2);
/// The top of the walls and the ceiling block, and the bottom of the playfield.
const TOP: Fx = Fx(Fx::ONE.raw() / 2);
const BOTTOM: Fx = Fx(LAUNCHER.y.raw() - Fx::ONE.raw());

fn at(v: Vec2Fx) -> WorldPos {
    WorldPos::from_units(v.x, v.y)
}

/// A rect spanning `x0..x1` and `y0..y1`.
fn span(out: &mut DrawList, id: u32, x: [Fx; 2], y: [Fx; 2], color: Color) {
    let center = Vec2Fx::new(
        Fx((x[0].raw() + x[1].raw()) / 2),
        Fx((y[0].raw() + y[1].raw()) / 2),
    );
    let half = Vec2Fx::new(Fx((x[1] - x[0]).raw() / 2), Fx((y[1] - y[0]).raw() / 2));
    let item = DrawItem::Rect {
        center: at(center),
        half,
        color,
    };
    out.push(id, true, item);
}

fn ball(out: &mut DrawList, id: u32, center: Vec2Fx, radius: Fx, color: Color) {
    out.push(
        id,
        false,
        DrawItem::Circle {
            center: at(center),
            radius,
            color,
        },
    );
}

/// Folds an x that ran past a side wall back inside, as a bouncing shot would travel.
fn fold(x: Fx) -> Fx {
    let (lo, hi) = (RADIUS, WIDTH - RADIUS);
    let span = (hi - lo).raw();
    let t = (x - lo).raw().rem_euclid(2 * span);
    lo + Fx(if t > span { 2 * span - t } else { t })
}

pub fn draw(state: &PopfallState, out: &mut DrawList) {
    let tint = |c: u8| match state.over {
        true => Color::Gray,
        false => PALETTE[usize::from(c.clamp(1, 7)) - 1],
    };
    let (left, right) = (Fx::ZERO - HALF, WIDTH + HALF);
    span(out, 1, [Fx::ZERO, WIDTH], [BOTTOM, TOP], Color::Black);
    span(out, 2, [left, Fx::ZERO], [BOTTOM, TOP], Color::Gray);
    span(out, 3, [WIDTH, right], [BOTTOM, TOP], Color::Gray);
    let top = ceiling(state.presses);
    let edge = Fx(Fx::ONE.raw() / 8);
    span(out, 4, [left, right], [top, TOP], Color::Gray);
    span(out, 5, [Fx::ZERO, WIDTH], [top, top + edge], Color::White);
    let danger = ceiling(0) - RADIUS - RADIUS - Fx((DANGER_ROW as i32 - 1) * ROW_HEIGHT.raw());
    let thin = Fx(Fx::ONE.raw() / 20);
    span(
        out,
        6,
        [Fx::ZERO, WIDTH],
        [danger - thin, danger + thin],
        Color::Red,
    );

    for (r, c) in Grid::positions() {
        let color = state.grid.get(r, c);
        if color != 0 {
            let id = 100 + (r * super::COLS + c) as u32;
            ball(out, id, cell_center(r, c, state.presses), BALL, tint(color));
        }
    }
    if let Some(shot) = &state.shot {
        ball(out, 50, shot.pos, BALL, tint(shot.color));
    } else if !state.over {
        let dir = direction(state.aim);
        for k in 0..8 {
            let d = Fx::from_int(k + 2) - Fx(Fx::ONE.raw() * 3 / 10 * k);
            let p = LAUNCHER + dir * d;
            let dot = Vec2Fx::new(fold(p.x), p.y);
            ball(
                out,
                60 + k as u32,
                dot,
                Fx(Fx::ONE.raw() / 12),
                Color::White,
            );
        }
    }
    let base = Vec2Fx::new(LAUNCHER.x, LAUNCHER.y - Fx(Fx::ONE.raw() * 7 / 10));
    let base_half = Vec2Fx::new(Fx::ONE, Fx(Fx::ONE.raw() / 4));
    span(
        out,
        7,
        [base.x - base_half.x, base.x + base_half.x],
        [base.y - base_half.y, base.y + base_half.y],
        Color::Gray,
    );
    ball(out, 51, LAUNCHER, BALL, tint(state.current));
    let next = Vec2Fx::new(LAUNCHER.x - Fx::from_int(2), LAUNCHER.y - HALF);
    ball(out, 52, next, Fx(Fx::ONE.raw() * 3 / 10), tint(state.next));

    let number = |pos: Vec2Fx, value: u32, color: Color| DrawItem::Number {
        pos: at(pos),
        value,
        digit_height: Fx::ONE,
        color,
    };
    let level = Vec2Fx::new(Fx::from_int(-3), Fx::from_int(-1));
    out.push(1000, false, number(level, state.level, Color::Yellow));
    let score = Vec2Fx::new(WIDTH + Fx::from_int(3), Fx::from_int(-1));
    out.push(1001, false, number(score, state.score, Color::White));
}
