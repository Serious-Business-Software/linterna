//! Pictures of random art, places, sizes, parts, mirrors, tints, flashes, blends and clips, compared with the plain rule
//! worked out here for each pixel alone.

use crate::atlas::{Art, atlas, half};
use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::one_bit::OneBit;
use game::{
    BlendMode, ClipRect, Color, DrawItem, DrawList, Rgba, SourceRect, Space, SpriteId, View,
};
use render_mono::{Renderer, Scene};

const SIZE: [i32; 2] = [100, 40];
const FRAMES: u16 = 3;

/// Numbers that only look random, the same on every machine.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: i32) -> i32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963);
        ((self.0 >> 33) % sides as u64) as i32
    }

    fn coin(&mut self) -> bool {
        self.roll(2) == 1
    }
}

/// Black, white and clear without an order that a mistake could hide in.
fn speck(x: u16, y: u16) -> [u8; 2] {
    let mix = (u32::from(x) * 0x9E37 + u32::from(y) * 0x79B9).wrapping_mul(0x85EB_CA6B) >> 13;
    [[0, 255], [255, 255], [0, 255], [255, 255], [77, 0]][(mix % 5) as usize]
}

fn matrix(finest: [[i32; 2]; 2], x: i32, y: i32) -> i32 {
    let step = |k: i32| [[0, 2], [3, 1]][((y >> k) & 1) as usize][((x >> k) & 1) as usize];
    let place = 16 * finest[(y & 1) as usize][(x & 1) as usize] + 4 * step(1) + step(2);
    (4 * place + 2).clamp(13, 243)
}

/// One item: the part of the art's frame, the box it goes to and the rest.
#[derive(Debug)]
struct Case {
    frame: u16,
    part: [i32; 4],
    to: [i32; 4],
    flip: [bool; 2],
    tint: Rgba,
    flash: Option<Rgba>,
    blend: BlendMode,
    clip: Option<[i32; 4]>,
}

/// The picture by the contract's words, a pixel at a time, over `under`.
fn plain(
    case: &Case,
    art: [u16; 2],
    under: &dyn Fn(i32, i32) -> bool,
    look: OneBit,
    [x, y]: [i32; 2],
) -> bool {
    let below = under(x, y);
    let [left, top, right, bottom] = case.to;
    let inside = |[a, b, c, d]: [i32; 4]| (a..c).contains(&x) && (b..d).contains(&y);
    if !inside(case.to) || !case.clip.is_none_or(inside) {
        return below;
    }
    let near = |i: i32, count: i32, size: i32| (2 * i + 1) * size / (2 * count);
    let [px, py, pw, ph] = case.part;
    let i = if case.flip[0] {
        right - 1 - x
    } else {
        x - left
    };
    let j = if case.flip[1] {
        bottom - 1 - y
    } else {
        y - top
    };
    let (u, v) = (
        px + near(i, right - left, pw),
        py + near(j, bottom - top, ph),
    );
    let [light, alpha] = speck(u as u16 + case.frame * art[0], v as u16).map(i32::from);
    let part = |a: i32, b: i32| (a * b + 127) / 255;
    let luma = |c: Rgba| (77 * i32::from(c.r) + 150 * i32::from(c.g) + 29 * i32::from(c.b)) >> 8;
    let flash = case.flash.unwrap_or(Rgba::new(0, 0, 0, 0));
    let to = i32::from(flash.a);
    let light = part(part(light, luma(case.tint)), 255 - to) + part(luma(flash), to);
    let alpha = part(alpha, case.tint.a.into());
    let least = |finest| match look {
        OneBit::PATTERN => matrix(finest, (x - left) & 7, (y - top) & 7),
        _ => 128,
    };
    let white = light >= least([[0, 2], [3, 1]]);
    if case.tint.a <= 12 || alpha < least([[0, 1], [2, 3]]) {
        return below;
    }
    match case.blend {
        BlendMode::Alpha => white,
        BlendMode::Add | BlendMode::Screen => below | white,
        BlendMode::Multiply => below & white,
    }
}

fn case(dice: &mut Dice, art: [u16; 2], stretch: Option<i32>) -> Case {
    let [w, h] = art.map(i32::from);
    let part = if dice.coin() {
        [0, 0, w, h]
    } else {
        let (x, y) = (dice.roll(w), dice.roll(h));
        [x, y, 1 + dice.roll(w - x), 1 + dice.roll(h - y)]
    };
    let [wide, high] = match stretch {
        Some(times) => [part[2] * times, part[3] * times],
        None => [1 + dice.roll(130), 1 + dice.roll(50)],
    };
    let (left, top) = (
        dice.roll(SIZE[0] + wide) - wide,
        dice.roll(SIZE[1] + high) - high,
    );
    let value =
        |dice: &mut Dice| [0, 255, 128, 64, 12, 243, dice.roll(256) as u8][dice.roll(7) as usize];
    let color = |dice: &mut Dice| {
        let grey = value(dice);
        Rgba::new(grey, grey, grey, value(dice))
    };
    let tint = if dice.coin() {
        Rgba::new(255, 255, 255, 255)
    } else {
        color(dice)
    };
    // An item of the engine carries one of these three, and only a whole frame is mirrored top to bottom.
    let (mut flash, mut blend, mut clip) = (None, BlendMode::Alpha, None);
    match dice.roll(6) {
        0 => flash = Some(color(dice)),
        1 => blend = BlendMode::Add,
        2 => blend = BlendMode::Multiply,
        3 => blend = BlendMode::Screen,
        4 => {
            let (x, y) = (dice.roll(SIZE[0]), dice.roll(SIZE[1]));
            clip = Some([x, y, x + dice.roll(60), y + dice.roll(30)]);
        }
        _ => {}
    }
    Case {
        frame: dice.roll(FRAMES.into()) as u16,
        part,
        to: [left, top, left + wide, top + high],
        flip: [dice.coin(), dice.coin() && part == [0, 0, w, h]],
        tint,
        flash,
        blend,
        clip,
    }
}

/// The item of a case.
fn item(case: &Case, sprite: SpriteId, art: [u16; 2]) -> DrawItem {
    let [left, top, right, bottom] = case.to;
    let center = WorldPos::from_units(Fx::ratio(left + right, 2), Fx::ratio(top + bottom, 2));
    let half = half((right - left) as u16, (bottom - top) as u16);
    let (frame, tint, flip_x) = (case.frame, Color::Rgba(case.tint), case.flip[0]);
    if case.part == [0, 0, art[0].into(), art[1].into()] {
        return DrawItem::SpriteEx {
            center,
            half,
            angle: Angle::ZERO,
            scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
            sprite,
            frame,
            flip_x,
            flip_y: case.flip[1],
            tint,
            layer: 0,
        };
    }
    let [x, y, w, h] = case.part.map(|v| v as u16);
    DrawItem::SpriteRect {
        center,
        half,
        sprite,
        frame,
        source: SourceRect::new(x, y, w, h),
        flip_x,
        tint,
        layer: 0,
    }
}

/// Compares `count` pictures of random cases, and gives the pixels that were worked out one by one.
pub fn compare(look: OneBit, seed: u64, count: u32, stretch: Option<i32>) -> u32 {
    let mut dice = Dice(seed);
    let mut dots = 0;
    for art in [[7, 5], [32, 9], [33, 12], [64, 6], [75, 20]] {
        let sprite = atlas(&[Art::new(art, FRAMES, speck)]);
        let mut renderer = Renderer::new(SIZE.map(|v| v as u16), look);
        for at in 0..count {
            let case = case(&mut dice, art, stretch);
            let mut list = DrawList::default();
            let mut picture = |list: &DrawList| {
                let view = View {
                    center: crate::atlas::at(0, 0),
                    half_height: Fx::from_int(16),
                };
                let background = Some(Color::Rgba(Rgba::new(128, 128, 128, 255)));
                let scene = Scene {
                    list,
                    view,
                    background,
                };
                let frame = renderer.draw(&scene).clone();
                dots += renderer.work().dots;
                assert_eq!(renderer.report().found().count(), 0);
                frame
            };
            let under = picture(&list);
            let item = item(&case, sprite, art);
            match (case.clip, case.flash) {
                (Some([x, y, right, bottom]), _) => {
                    let [w, h] = [right - x, bottom - y].map(|v| v as u16);
                    let clip = ClipRect::new(x as i16, y as i16, w, h);
                    list.push_clipped(1, false, item, clip);
                }
                (_, Some(flash)) => list.push_flashed(Space::Screen, 1, false, item, flash),
                _ => list.push_blended(Space::Screen, 1, false, item, case.blend),
            }
            let drawn = picture(&list);
            let under = |x: i32, y: i32| under.white(x as u16, y as u16);
            for (x, y) in (0..SIZE[1]).flat_map(|y| (0..SIZE[0]).map(move |x| (x, y))) {
                let white = plain(&case, art, &under, look, [x, y]);
                assert_eq!(
                    drawn.white(x as u16, y as u16),
                    white,
                    "{at}: {x}, {y} of {case:?}"
                );
            }
        }
    }
    dots
}
