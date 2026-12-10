//! How Juice lab looks: flat shapes on a slate ring, drawn only from the state. Each presentation effect reads its
//! switch here and the fight's bookkeeping for it; none of this runs in a tick.

use super::JuiceState;
use super::arena::{
    ACTIVE, BOT_WINDUP, FIST, FLASH_TICKS, Fighter, HALF_H, HALF_W, PUNCH_TICKS, RADIUS, ring_view,
};
use linterna::game::FillShape;
use linterna::prelude::*;

/// The hit-flash material: `shaders/juice_flash.wgsl`, whitening a shape by its first custom value.
pub const FLASH: MaterialId = MaterialId::new("juice_flash");
/// Every shader the game registers, embedded so a released game needs no files.
pub const SHADERS: &[ShaderSource] = &[ShaderSource::material(
    "juice_flash",
    include_str!("../../shaders/juice_flash.wgsl"),
)];

const NIGHT: Rgba = Rgba::rgb(17, 19, 31);
const APRON: Rgba = Rgba::rgb(36, 40, 62);
const CANVAS: Rgba = Rgba::rgb(56, 63, 92);
const MARK: Rgba = Rgba::rgb(66, 74, 106);
const ROPE: Rgba = Rgba::rgb(226, 92, 96);
const POST: Rgba = Rgba::rgb(236, 232, 222);
const INK: Rgba = Rgba::rgb(16, 18, 30);
const PLAYER: Rgba = Rgba::rgb(84, 196, 232);
const BOT: Rgba = Rgba::rgb(246, 150, 84);
const DOWN: Rgba = Rgba::rgb(118, 120, 138);
const GLOVE: Rgba = Rgba::rgb(222, 56, 70);
const BOT_GLOVE: Rgba = Rgba::rgb(64, 66, 92);
const WARN: Rgba = Rgba::rgb(255, 214, 90);

/// The ring, or the shaken view when screen shake is on.
pub fn view(state: &JuiceState) -> View {
    if state.effects.shake {
        state.arena.camera.view()
    } else {
        ring_view()
    }
}

fn at(v: Vec2Fx) -> WorldPos {
    WorldPos::from_units(v.x, v.y)
}

fn fill(out: &mut DrawList, id: u32, center: Vec2Fx, half: Vec2Fx, shape: FillShape, color: Rgba) {
    out.push(id, false, fill_item(center, half, shape, color, 0));
}

fn fill_item(center: Vec2Fx, half: Vec2Fx, shape: FillShape, color: Rgba, layer: i8) -> DrawItem {
    DrawItem::Fill {
        center: at(center),
        half,
        shape,
        color,
        layer,
    }
}

fn square(n: Fx) -> Vec2Fx {
    Vec2Fx::new(n, n)
}

const fn fx(n: i32, d: i32) -> Fx {
    Fx::ratio(n, d)
}

pub fn draw(state: &JuiceState, out: &mut DrawList) {
    ring(out);
    let arena = &state.arena;
    for (n, bot) in arena.bots.iter().enumerate() {
        fighter(state, out, 200 + 20 * n as u32, bot, false);
    }
    fighter(state, out, 100, &arena.player, true);
    if state.effects.particles {
        arena.sparks.draw(out, 1000);
    }
    super::hud::draw(state, out);
}

fn ring(out: &mut DrawList) {
    let rect = FillShape::Rect;
    let o = Vec2Fx::ZERO;
    fill(out, 1, o, Vec2Fx::new(fx(16, 1), fx(10, 1)), rect, NIGHT);
    let apron = Vec2Fx::new(HALF_W + fx(3, 5), HALF_H + fx(3, 5));
    fill(out, 2, o, apron, rect, APRON);
    fill(out, 3, o, Vec2Fx::new(HALF_W, HALF_H), rect, CANVAS);
    fill(out, 4, o, square(fx(9, 5)), FillShape::Ellipse, MARK);
    fill(out, 5, o, square(fx(8, 5)), FillShape::Ellipse, CANVAS);
    let rope = fx(1, 16);
    for (i, sign) in [-1, 1].into_iter().enumerate() {
        let s = Fx::from_int(sign);
        let id = 6 + 4 * i as u32;
        let (x, y) = (
            Vec2Fx::new(HALF_W * s, Fx::ZERO),
            Vec2Fx::new(Fx::ZERO, HALF_H * s),
        );
        fill(out, id, y, Vec2Fx::new(HALF_W, rope), rect, ROPE);
        fill(out, id + 1, x, Vec2Fx::new(rope, HALF_H), rect, ROPE);
        for (k, other) in [-1, 1].into_iter().enumerate() {
            let corner = Vec2Fx::new(HALF_W * s, HALF_H * Fx::from_int(other));
            fill(out, id + 2 + k as u32, corner, square(fx(1, 4)), rect, POST);
        }
    }
}

/// How far the punching glove is out, 0 at rest to 1 at full reach; negative while a bot winds up.
fn extension(f: &Fighter, player: bool) -> Fx {
    let p = f.punch as i32;
    if f.punch == 0 {
        Fx::ZERO
    } else if !player && f.punch < BOT_WINDUP {
        -Fx::ratio(p.min(12), 30)
    } else if !player {
        Fx::ONE
    } else if f.punch < ACTIVE.start {
        Fx::ratio(p, 8)
    } else if ACTIVE.contains(&f.punch) {
        Fx::ONE
    } else {
        Fx::ratio(
            PUNCH_TICKS as i32 - p,
            (PUNCH_TICKS - ACTIVE.end + 1) as i32,
        )
    }
}

fn fighter(state: &JuiceState, out: &mut DrawList, id: u32, f: &Fighter, player: bool) {
    let down = f.hp == 0;
    let pos = f.pos;
    let shadow = Vec2Fx::new(RADIUS + fx(1, 10), fx(1, 5));
    let below = pos + Vec2Fx::new(Fx::ZERO, -fx(2, 5));
    fill(
        out,
        id,
        below,
        shadow,
        FillShape::Ellipse,
        Rgba::new(0, 0, 0, 90),
    );
    let (half, color) = if down {
        (Vec2Fx::new(RADIUS + fx(1, 10), RADIUS - fx(3, 20)), DOWN)
    } else {
        (square(RADIUS), if player { PLAYER } else { BOT })
    };
    // A guarded player blinks: no bot can shove them until it ends.
    let color = if f.guard > 0 && (f.guard / 6).is_multiple_of(2) {
        color.with_alpha(140)
    } else {
        color
    };
    let rim = half + square(fx(1, 16));
    fill(out, id + 1, pos, rim, FillShape::Ellipse, INK);
    let body = fill_item(pos, half, FillShape::Ellipse, color, 0);
    if state.effects.flash && f.flash > 0 {
        let strength = Fx::ratio(f.flash as i32, FLASH_TICKS as i32);
        let flash = MaterialUse::new(FLASH, [strength, Fx::ZERO, Fx::ZERO, Fx::ZERO]);
        out.push_material(Space::World, id + 2, false, body, flash);
    } else {
        out.push(id + 2, false, body);
    }
    if down {
        return;
    }
    let ahead = f.facing;
    let side = Vec2Fx::new(-ahead.y, ahead.x);
    for (k, eye) in [fx(1, 5), -fx(1, 5)].into_iter().enumerate() {
        let spot = pos + ahead * fx(1, 4) + side * eye + Vec2Fx::new(Fx::ZERO, fx(1, 8));
        fill(
            out,
            id + 3 + k as u32,
            spot,
            square(fx(1, 10)),
            FillShape::Ellipse,
            POST,
        );
    }
    let glove = if player { GLOVE } else { BOT_GLOVE };
    let reach = extension(f, player);
    for (k, s) in [Fx::ONE, -Fx::ONE].into_iter().enumerate() {
        let rest = pos + ahead * fx(2, 5) + side * (s * fx(9, 20));
        let spot = if k == 0 {
            rest + (f.fist() - rest) * reach.max(Fx::ZERO)
        } else {
            rest
        };
        let spot = if k == 0 && reach < Fx::ZERO {
            rest + ahead * reach
        } else {
            spot
        };
        let size = square(FIST - fx(1, 25));
        fill(
            out,
            id + 5 + 2 * k as u32,
            spot,
            size + square(fx(1, 20)),
            FillShape::Ellipse,
            INK,
        );
        let warn = !player && reach < Fx::ZERO && k == 0;
        let color = if warn { WARN } else { glove };
        fill(
            out,
            id + 6 + 2 * k as u32,
            spot,
            size,
            FillShape::Ellipse,
            color,
        );
    }
    if !player {
        pips(out, id + 10, f);
    }
}

/// A bot's hits left, as dots over its head.
fn pips(out: &mut DrawList, id: u32, f: &Fighter) {
    for n in 0..super::arena::BOT_HP {
        let x = Fx::ratio(n as i32 - 1, 3);
        let spot = f.pos + Vec2Fx::new(x, RADIUS + fx(3, 10));
        let color = if n < f.hp {
            POST
        } else {
            Rgba::new(0, 0, 0, 120)
        };
        fill(
            out,
            id + n,
            spot,
            square(fx(1, 12)),
            FillShape::Ellipse,
            color,
        );
    }
}

/// Bloom on the world when it is on, and the CRT finish over everything when that is.
pub fn render(state: &JuiceState, plan: &mut RenderPlan) {
    if state.effects.bloom {
        let bloom = PostPass::Bloom {
            threshold: 150,
            intensity: fx(6, 5),
            radius: 8,
        };
        plan.post(PostStage::World, bloom);
    }
    if state.effects.crt {
        let crt = PostPass::Crt {
            curvature: fx(1, 5),
            scanlines: 110,
            mask: 50,
        };
        plan.post(PostStage::Final, crt);
    }
}
