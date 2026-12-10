//! How Knockabout looks in the world: the stage's three layers in parallax with its ambient loop, shadows, the
//! fighters drawn far to near and mirrored to face each other, and the hit sparks and dust. Drawing reads only the
//! state; the presentation switches (shake, flash, sparks, CRT, bloom) are read here and nowhere in a tick.

use super::fight::{Act, FLASH_TICKS, Fight, Fighter};
use super::flow::{BrawlState, Phase, Screen};
use super::roster::{Anim, Brawler, Stage, dust, spark};
use crate::juice::FLASH;
use linterna::game::FillShape;
use linterna::prelude::*;

/// Draw ids: the stage, then each fighter's block, then puffs.
const STAGE_ID: u32 = 10;
const FIGHTER_ID: u32 = 100;
const PUFF_ID: u32 = 300;

fn at(x: Fx, y: Fx) -> WorldPos {
    WorldPos::from_units(x, y)
}

fn int(n: i32) -> Fx {
    Fx::from_int(n)
}

/// The frame of an animation `t` updates in, given each frame's ticks: looping, or holding the last frame.
pub fn frame_index(ticks: &[u32], t: u32, looped: bool) -> usize {
    let total: u32 = ticks.iter().sum::<u32>().max(1);
    let mut t = if looped { t % total } else { t.min(total - 1) };
    for (i, d) in ticks.iter().enumerate() {
        if t < *d {
            return i;
        }
        t -= d;
    }
    ticks.len() - 1
}

/// The atlas frame of `brawler`'s `anim` at `t` updates.
pub fn brawler_frame(brawler: Brawler, anim: Anim, ticks: &[u32], t: u32) -> u16 {
    let looped = matches!(anim, Anim::Idle | Anim::Walk | Anim::Win | Anim::Intro);
    let clip = brawler.clip(anim);
    clip.frames()[frame_index(ticks, t, looped).min(clip.frames().len() - 1)].frame
}

/// The stage's three layers. A layer at parallax factor `f` sits `cam_x * (1 - f)` along: the sky drifts, the
/// stalls or boats move a little more and the deck moves with the fighters.
pub fn stage(out: &mut DrawList, stage: Stage, cam_x: Fx, tick: u32, snap: bool) {
    let [back, mid, floor] = stage.layers();
    let (_, ambient) = stage.ambient().sprite_frame_at(u64::from(tick));
    let half = Vec2Fx::new(int(240), int(135));
    let layers = [
        (back, 0, int(7) / int(10)),
        (mid, ambient, int(4) / int(10)),
        (floor, 0, Fx::ZERO),
    ];
    for (n, (sprite, frame, shift)) in layers.into_iter().enumerate() {
        let item = crate::sprite(
            at(cam_x * shift, Fx::ZERO),
            half,
            sprite,
            frame,
            false,
            -10 + n as i8,
        );
        out.push(STAGE_ID + n as u32, snap, item);
    }
}

/// What a fighter shows: the animation, its frames' ticks and the updates into it.
fn pose(state: &BrawlState, fight: &Fight, n: usize) -> (Anim, Vec<u32>, u32) {
    let f = &fight.fighters[n];
    let game = state.game.as_ref();
    let winner = game.and_then(|m| m.winner);
    if state.screen == Screen::Victory && state.replay.is_none() {
        let anim = if winner == Some(n) {
            Anim::Win
        } else {
            Anim::Ko
        };
        return (anim, f.brawler.frame_ticks(anim, 100), state.t + 200);
    }
    if let Some(m) = game.filter(|m| state.replay.is_none() && m.phase == Phase::Intro) {
        return (Anim::Intro, f.brawler.frame_ticks(Anim::Intro, 100), m.t);
    }
    let won = fight.outcome.and_then(|o| o.winner) == Some(n) && fight.outro < 90;
    if won && f.act == Act::Idle {
        return (
            Anim::Win,
            f.brawler.frame_ticks(Anim::Win, 100),
            90 - fight.outro,
        );
    }
    f.anim()
}

/// The fighters far to near, their shadows, and the puffs.
pub fn fighters(state: &BrawlState, fight: &Fight, out: &mut DrawList) {
    let mut order = [0, 1];
    order.sort_by_key(|&n| std::cmp::Reverse(fight.fighters[n].pos.y));
    // Each fighter keeps its own draw ids whichever is in front, so a swap in depth never blends one into the other.
    for n in order {
        let (anim, ticks, t) = pose(state, fight, n);
        fighter(
            state,
            &fight.fighters[n],
            anim,
            &ticks,
            t,
            FIGHTER_ID + 10 * n as u32,
            out,
        );
    }
    if !state.effects.particles {
        return;
    }
    let now = fight.time.updates();
    for p in &fight.puffs {
        let clip = if p.dust { dust() } else { spark() };
        let (sprite, frame) = clip.sprite_frame_at(now - p.born);
        let center = at(p.pos.x, p.pos.y + if p.dust { int(10) } else { Fx::ZERO });
        let half = Vec2Fx::new(int(16), int(16));
        out.push(
            // Named by when and what they are, so one expiring never hands its id to the next.
            PUFF_ID + (2 * p.born + u64::from(p.dust)) as u32 % 4000,
            false,
            crate::sprite(center, half, sprite, frame, p.flip, 3),
        );
    }
}

fn fighter(
    state: &BrawlState,
    f: &Fighter,
    anim: Anim,
    ticks: &[u32],
    t: u32,
    id: u32,
    out: &mut DrawList,
) {
    let (x, y) = (f.pos.x, f.pos.y);
    let lying = anim == Anim::Ko && t > ticks.iter().take(2).sum::<u32>();
    let shadow = DrawItem::Fill {
        center: at(x, y + int(1)),
        half: Vec2Fx::new(int(if lying { 26 } else { 17 }), int(4)),
        shape: FillShape::Ellipse,
        color: Rgba::new(8, 6, 20, 110),
        layer: -1,
    };
    let snap = !matches!(state.screen, Screen::Match | Screen::Victory);
    out.push(id, snap, shadow);
    let frame = brawler_frame(f.brawler, anim, ticks, t);
    let body = crate::sprite(
        at(x, y + int(28)),
        Vec2Fx::new(int(32), int(32)),
        f.brawler.sprite(),
        frame,
        !f.right,
        1,
    );
    if state.effects.flash && f.flash > 0 {
        let strength = Fx::ratio(f.flash as i32, FLASH_TICKS as i32);
        let flash = MaterialUse::new(FLASH, [strength, Fx::ZERO, Fx::ZERO, Fx::ZERO]);
        out.push_material(Space::World, id + 1, snap, body, flash);
    } else {
        out.push(id + 1, snap, body);
    }
}

/// The world for every screen: the title's lineup, the select screen's two picks, a match, or the victory.
pub fn draw(state: &BrawlState, out: &mut DrawList) {
    match state.screen {
        Screen::Title => {
            stage(out, Stage::Market, Fx::ZERO, state.tick, true);
            for (n, b) in Brawler::ALL.into_iter().enumerate() {
                let x = int(-150 + 100 * n as i32);
                let right = n < 2;
                let pos = Vec2Fx::new(x, int(-112 + 6 * (n as i32 % 2)));
                let ticks = b.frame_ticks(Anim::Idle, 100);
                let f = standing(b, pos, right);
                fighter(
                    state,
                    &f,
                    Anim::Idle,
                    &ticks,
                    state.tick + 37 * n as u32,
                    FIGHTER_ID + 10 * n as u32,
                    out,
                );
            }
        }
        Screen::Select | Screen::Stages => {
            let shown = if state.screen == Screen::Stages {
                Stage::ALL[state.stage]
            } else {
                Stage::Harbor
            };
            stage(out, shown, Fx::ZERO, state.tick, true);
            if state.screen == Screen::Select {
                for p in 0..2 {
                    let b = state.picked[p].unwrap_or(Brawler::ALL[state.cursor[p]]);
                    let anim = if state.picked[p].is_some() {
                        Anim::Win
                    } else {
                        Anim::Idle
                    };
                    let pos = Vec2Fx::new(int(if p == 0 { -150 } else { 150 }), int(-118));
                    let ticks = b.frame_ticks(anim, 100);
                    fighter(
                        state,
                        &standing(b, pos, p == 0),
                        anim,
                        &ticks,
                        state.t,
                        FIGHTER_ID + 10 * p as u32,
                        out,
                    );
                }
            }
        }
        Screen::Match | Screen::Victory => {
            if let (Some(m), Some(fight)) = (&state.game, state.shown()) {
                stage(out, m.stage, fight.cam_x, state.tick, false);
                fighters(state, fight, out);
            }
        }
    }
}

/// A brawler standing at `pos`, for the menus.
fn standing(b: Brawler, pos: Vec2Fx, right: bool) -> Fighter {
    let mut f = Fight::new(Default::default(), 0, [b, b], [false; 2]).fighters[0].clone();
    f.pos = pos;
    f.right = right;
    f
}

/// The stage view, shaken when screen shake is on.
pub fn view(state: &BrawlState) -> View {
    let Some(fight) = state
        .shown()
        .filter(|_| matches!(state.screen, Screen::Match | Screen::Victory))
    else {
        return super::stage_view(Fx::ZERO);
    };
    let mut view = super::stage_view(fight.cam_x);
    if state.effects.shake {
        let shake = WorldPos::from_units(Fx::ZERO, Fx::ZERO).delta_to(fight.camera.view().center);
        view.center = view.center.offset(shake);
    }
    view
}

/// Bloom on the world when it is on, and the CRT finish over everything when that is.
pub fn render(state: &BrawlState, plan: &mut RenderPlan) {
    if state.effects.bloom {
        let bloom = PostPass::Bloom {
            threshold: 170,
            intensity: Fx::ratio(4, 5),
            radius: 8,
        };
        plan.post(PostStage::World, bloom);
    }
    if state.effects.crt {
        let crt = PostPass::Crt {
            curvature: Fx::ratio(1, 5),
            scanlines: 120,
            mask: 50,
        };
        plan.post(PostStage::Final, crt);
    }
}
