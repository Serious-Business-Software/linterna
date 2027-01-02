//! What Drop Line looks like. Greys become patterns, so the water darkens with depth in black and white pixels alone;
//! fish are black with a white edge, which reads on any of them.

use crate::{DropLine, Kind, LINE, Phase, ROD, SUB, State, sprites};
use core::fmt::Arguments;
use handheld::game::FillShape;
use handheld::prelude::*;

const BLACK: Rgba = Rgba::rgb(0, 0, 0);
const WHITE: Rgba = Rgba::rgb(255, 255, 255);
/// The middle of the reel on the screen, and its size.
const REEL: [i32; 2] = [370, 208];
/// How much sea has one grey, in pixels, and the greys from the surface down.
const BAND: i32 = 64;
const WATER: [u8; 10] = [226, 204, 182, 160, 138, 116, 94, 74, 56, 40];
/// Where the sea ends.
const FLOOR: i32 = 610;

fn px(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

/// Puts things on the screen, in front of what came before.
struct Pen<'a> {
    out: &'a mut DrawList,
    /// The sea's surface on the screen.
    top: i32,
    id: u32,
}

impl Pen<'_> {
    fn push(&mut self, item: DrawItem) {
        self.id += 1;
        self.out.push_in(Space::Screen, self.id, false, item);
    }

    /// A shape by its left, top, width and height.
    fn fill(&mut self, [x, y, w, h]: [i32; 4], shape: FillShape, color: Rgba) {
        self.push(DrawItem::Fill {
            center: WorldPos::from_units(Fx::ratio(2 * x + w, 2), Fx::ratio(2 * y + h, 2)),
            half: Vec2Fx::new(Fx::ratio(w, 2), Fx::ratio(h, 2)),
            shape,
            color,
            layer: 0,
        });
    }

    fn rect(&mut self, at: [i32; 4], color: Rgba) {
        self.fill(at, FillShape::Rect, color);
    }

    fn oval(&mut self, at: [i32; 4], color: Rgba) {
        self.fill(at, FillShape::Ellipse, color);
    }

    fn line(&mut self, points: impl IntoIterator<Item = Vec2Fx>, width: i32, color: Rgba) {
        let rings = self.out.open_line(points);
        self.push(DrawItem::Polyline {
            origin: WorldPos::default(),
            rings,
            width: Fx::from_int(width),
            color,
            layer: 0,
        });
    }

    /// A sprite in its own size around a point.
    fn sprite(&mut self, sprite: SpriteId, frame: u32, [x, y]: [i32; 2], flip_x: bool) {
        let [w, h] = sprite.size(frame as _).map(i32::from);
        self.push(DrawItem::Sprite {
            center: WorldPos::from_units(Fx::ratio(2 * x + w % 2, 2), Fx::ratio(2 * y + h % 2, 2)),
            half: Vec2Fx::new(Fx::ratio(w, 2), Fx::ratio(h, 2)),
            sprite,
            frame: frame as _,
            flip_x,
            tint: Color::White,
            layer: 0,
        });
    }

    fn text(
        &mut self,
        value: Arguments<'_>,
        [x, y]: [i32; 2],
        px: u16,
        align: Align,
        color: Color,
    ) {
        let text = self.out.label(value);
        self.push(DrawItem::Text {
            pos: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
            text,
            font: FontId::DEFAULT,
            px,
            color,
            align,
            max_width: None,
            layer: 0,
        });
    }
}

pub fn draw(state: &State, out: &mut DrawList) {
    let line = state.line / SUB;
    // The hook stays in the middle once it is deep enough, down to the floor.
    let mut pen = Pen {
        out,
        top: -(line - 120).clamp(-92, FLOOR + 14 - 240),
        id: 0,
    };
    sky(state, &mut pen);
    sea(state, &mut pen);
    for fish in &state.fish {
        let at = [fish.x / SUB, pen.top + fish.y / SUB];
        swimmer(&mut pen, fish.kind, state.now, at, fish.speed < 0);
    }
    tackle(state, &mut pen);
    hud(state, &mut pen);
    match state.phase {
        Phase::Title => card(
            &mut pen,
            format_args!("Drop Line"),
            [
                format_args!("Crank: let the line down, reel it in"),
                format_args!("A: fish     B: go on from last time"),
            ],
        ),
        Phase::Over => card(
            &mut pen,
            format_args!("{} points", state.score),
            [
                format_args!("Best today: {}", state.best),
                format_args!("A: once more"),
            ],
        ),
        Phase::Fishing => {}
    }
}

fn sky(state: &State, pen: &mut Pen) {
    let top = pen.top;
    if top <= 0 {
        return;
    }
    pen.rect([0, 0, 400, top + 4], WHITE);
    pen.oval([318, top - 68, 40, 40], Rgba::rgb(200, 200, 200));
    let drift = (state.now / 12 % 520) as i32;
    for (x, y) in [(40, 66), (230, 54), (410, 72)] {
        let x = (x + drift) % 520 - 80;
        for [dx, dy, w, h] in [[0, 8, 44, 10], [8, 0, 22, 16], [22, 3, 18, 14]] {
            pen.oval([x + dx, top - y + dy, w, h], Rgba::rgb(228, 228, 228));
        }
    }
}

fn sea(state: &State, pen: &mut Pen) {
    let top = pen.top;
    for (band, grey) in (0..).zip(WATER) {
        let y = top + band * BAND;
        if (-BAND..240).contains(&y) {
            pen.rect([0, y, 400, BAND], Rgba::rgb(grey, grey, grey));
        }
    }
    if top > -10 {
        // Two lines of waves that pass each other.
        for (row, way) in [(0, 1), (7, -1)] {
            let wave = |i: i32| {
                let turn = i * 32 + way * (state.now % 360) as i32 * 3;
                let up = Angle::from_degrees_fx(Fx::from_int(turn % 360)).sin() * Fx::from_int(2);
                px(i * 8, top + row) + Vec2Fx::new(Fx::ZERO, up)
            };
            pen.line((0..=50).map(wave), 2, BLACK);
        }
    }
    // Bubbles, each at its own pace.
    for i in 0..9 {
        let deep = 600 - (state.now as i32 * (2 + i % 3) / 2 + i * 137) % 580;
        let size = 3 + i % 3;
        let x = (i * 97 + 31) % 400 + (deep / 9 % 5 - 2).abs();
        let y = top + deep;
        if (0..240).contains(&y) {
            pen.oval([x, y, size + 2, size + 2], WHITE);
            pen.oval([x + 1, y + 1, size, size], BLACK);
        }
    }
    if top + FLOOR - 20 < 240 {
        for i in 0..13 {
            let frame = [0, 2, 0, 1, 3, 0, 2, 2, 0, 1, 0, 3, 0][i as usize];
            pen.sprite(sprites::BED, frame, [i * 32 + 8, top + FLOOR - 4], false);
        }
    }
}

fn swimmer(pen: &mut Pen, kind: Kind, now: u32, at: [i32; 2], left: bool) {
    let (sprite, pace) = match kind {
        Kind::Minnow => (sprites::MINNOW, 4),
        Kind::Bream => (sprites::BREAM, 7),
        Kind::Pike => (sprites::PIKE, 6),
        Kind::Jelly => (sprites::JELLY, 14),
    };
    if (-20..260).contains(&at[1]) {
        pen.sprite(sprite, now / pace % 2, at, left);
    }
}

/// The boat, the line and what is on it.
fn tackle(state: &State, pen: &mut Pen) {
    let (top, boat) = (pen.top, state.boat / SUB);
    let bob = [0, 0, 1, 1, 2, 2, 1, 1][(state.now / 5 % 8) as usize];
    let hook = [state.hook / SUB, top + state.line / SUB];
    let tip = px(boat + ROD, top - 37 + bob);
    // White beside black shows on any grey.
    let end = px(hook[0] + 1, hook[1] - 6);
    pen.line([tip + px(1, 0), end + px(1, 0)], 1, WHITE);
    pen.line([tip, end], 1, BLACK);
    if top > -30 {
        pen.sprite(sprites::BOAT, 0, [boat, top - 17 + bob], false);
    }
    if let Some(kind) = state.catch {
        // It hangs by its mouth and pulls to one side, then the other.
        let pull = if state.now % 16 < 8 { 1 } else { -1 };
        let reach = match kind {
            Kind::Minnow => 7,
            Kind::Bream => 13,
            Kind::Pike | Kind::Jelly => 25,
        };
        swimmer(
            pen,
            kind,
            2 * state.now,
            [hook[0] - pull * reach, hook[1] + 5],
            pull < 0,
        );
    }
    pen.sprite(sprites::HOOK, 0, hook, false);
    if state.stung % 6 > 2 {
        for [x, y] in [[-14, -10], [14, -10], [-14, 12], [14, 12]] {
            let near = px(hook[0] + x / 2, hook[1] + y / 2);
            pen.line([near, px(hook[0] + x, hook[1] + y)], 3, WHITE);
        }
    }
}

fn hud(state: &State, pen: &mut Pen) {
    pen.rect([0, 0, 400, 22], BLACK);
    let secs = state.left.div_ceil(DropLine::TICK_RATE);
    let deep = (state.line / SUB - LINE[0]) / 10;
    pen.text(
        format_args!("Score {}", state.score),
        [8, 3],
        16,
        Align::Left,
        Color::White,
    );
    pen.text(
        format_args!("{deep} m"),
        [200, 3],
        16,
        Align::Center,
        Color::White,
    );
    pen.text(
        format_args!("{}:{:02}", secs / 60, secs % 60),
        [392, 3],
        16,
        Align::Right,
        Color::White,
    );
    if state.phase != Phase::Fishing {
        return;
    }
    // The reel turns with the crank.
    let [x, y] = REEL;
    pen.oval([x - 25, y - 25, 50, 50], WHITE);
    pen.oval([x - 23, y - 23, 46, 46], BLACK);
    pen.oval([x - 20, y - 20, 40, 40], WHITE);
    // What is out has left the spool.
    let spool = 34 - (state.line / SUB) / 30;
    let half = spool / 2;
    pen.oval(
        [x - half, y - half, 2 * half, 2 * half],
        Rgba::rgb(120, 120, 120),
    );
    let crank = Crank {
        angle: state.handle as u16,
        ..Crank::default()
    };
    let way = crank.direction();
    let end = Vec2Fx::new(way.x * Fx::from_int(17), -(way.y * Fx::from_int(17)));
    pen.line([px(x, y), px(x, y) + end], 5, BLACK);
    let knob = [
        x + ((end.x.raw() + 32_768) >> 16),
        y + ((end.y.raw() + 32_768) >> 16),
    ];
    pen.oval([knob[0] - 6, knob[1] - 6, 12, 12], BLACK);
    pen.oval([knob[0] - 3, knob[1] - 3, 6, 6], WHITE);
}

fn card(pen: &mut Pen, title: Arguments<'_>, lines: [Arguments<'_>; 2]) {
    pen.rect([48, 118, 304, 92], BLACK);
    pen.rect([50, 120, 300, 88], WHITE);
    pen.rect([53, 123, 294, 82], BLACK);
    pen.rect([54, 124, 292, 80], WHITE);
    pen.text(title, [200, 127], 32, Align::Center, Color::Black);
    for (y, line) in [166, 184].into_iter().zip(lines) {
        pen.text(line, [200, y], 16, Align::Center, Color::Black);
    }
}
