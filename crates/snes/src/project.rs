//! Turns what a game draws into the memories of the PPU.

use crate::bg::{Fill, Fills, Texts};
use crate::obj::{Art, Look, Sprites, packed};
use crate::ppu::{PpuFrame, SCREEN_HEIGHT, SCREEN_WIDTH, rgb_to_bgr555};
use alloc::format;
use alloc::vec::Vec;
use fixed::{Fx, Vec2Fx, WorldPos};
use game::text::Align;
use game::{Color, DrawItem, DrawList, FillShape, Rgba, Space, SpriteId, View};

/// Draws [`DrawList`]s into a [`PpuFrame`], and keeps what the next one can use again.
pub struct Projector {
    /// Pixels of the screen for each unit of a screen position, across and down.
    screen: [Scale; 2],
    frame: PpuFrame,
    /// The space and layer of each item of the last picture, and the items in the order of those.
    keys: Vec<u16>,
    order: Vec<u16>,
    sprites: Sprites,
    /// What each item was in the last picture if it was a simple sprite.
    known: Vec<Option<Known>>,
    fills: Fills,
    texts: Texts,
}

/// A sprite that was shown at its own size, with the number of its image. The next picture most often has it again
/// somewhere else, which needs much less work than a new one.
struct Known {
    sprite: SpriteId,
    frame: u16,
    flip_x: bool,
    tint: Color,
    half: Vec2Fx,
    image: usize,
}

/// A number of pixels for a length, as a fraction. Most games draw 1 to 1.
#[derive(Clone, Copy)]
struct Scale {
    pixels: i64,
    units: i64,
    same: bool,
}

impl Scale {
    fn new(pixels: u16, raw: i32) -> Scale {
        let (pixels, units) = (i64::from(pixels), i64::from(raw.max(1)));
        Scale {
            pixels,
            units,
            same: pixels << 16 == units,
        }
    }

    /// The pixel nearest to `raw`, a length in the bits of an [`Fx`].
    fn of(self, raw: i32) -> i32 {
        if self.same {
            return nearest_pixel(raw);
        }
        (i64::from(raw) * self.pixels + self.units / 2).div_euclid(self.units) as i32
    }
}

/// How positions in one space become pixels: the scale, the position in the middle of the screen, and its pixel.
struct Map {
    scale: [Scale; 2],
    origin: WorldPos,
    middle: [i32; 2],
    /// Whether Y grows upward.
    up: bool,
    /// Whether a position less than a chunk from the origin is a pixel, as in most screen space.
    plain: bool,
}

/// The pixel nearest to `raw`, a number of pixels in the bits of an [`Fx`].
fn nearest_pixel(raw: i32) -> i32 {
    raw.wrapping_add(0x8000) >> 16
}

impl Map {
    fn delta(&self, pos: &WorldPos) -> [i32; 2] {
        let (to, from) = (pos.local, self.origin.local);
        let d = if pos.chunk == self.origin.chunk {
            Vec2Fx::new(to[0].sub(from[0]), to[1].sub(from[1]))
        } else {
            self.origin.delta_to(*pos)
        };
        [d.x.raw(), if self.up { d.y.neg().raw() } else { d.y.raw() }]
    }

    fn pixel(&self, i: usize, raw: i32) -> i32 {
        self.middle[i] + self.scale[i].of(raw)
    }

    fn point(&self, pos: &WorldPos) -> [i32; 2] {
        let [x, y] = self.delta(pos);
        [self.pixel(0, x), self.pixel(1, y)]
    }

    /// Left, top, right and bottom of what is `half` as large around `center`.
    fn area(&self, center: &WorldPos, half: Vec2Fx) -> [i32; 4] {
        if self.plain && center.chunk == [0, 0] {
            let ([x, y], [w, h]) = (center.local.map(Fx::raw), [half.x.raw(), half.y.raw()]);
            return [
                x.wrapping_sub(w),
                y.wrapping_sub(h),
                x.wrapping_add(w),
                y.wrapping_add(h),
            ]
            .map(nearest_pixel);
        }
        let [x, y] = self.delta(center);
        let (w, h) = (half.x.raw(), half.y.raw());
        [
            self.pixel(0, x.wrapping_sub(w)),
            self.pixel(1, y.wrapping_sub(h)),
            self.pixel(0, x.wrapping_add(w)),
            self.pixel(1, y.wrapping_add(h)),
        ]
    }

    /// The top left corner of an image and its size, which does not depend on where the image is.
    fn image(&self, center: &WorldPos, half: Vec2Fx) -> ([i32; 2], [i32; 2]) {
        if self.plain && center.chunk == [0, 0] {
            let ([x, y], [w, h]) = (center.local.map(Fx::raw), [half.x.raw(), half.y.raw()]);
            return (
                [x.wrapping_sub(w), y.wrapping_sub(h)].map(nearest_pixel),
                [w.saturating_mul(2), h.saturating_mul(2)].map(nearest_pixel),
            );
        }
        let [x, y] = self.delta(center);
        let (w, h) = (half.x.raw(), half.y.raw());
        let corner = [
            self.pixel(0, x.wrapping_sub(w)),
            self.pixel(1, y.wrapping_sub(h)),
        ];
        let size = [w.saturating_mul(2), h.saturating_mul(2)];
        (
            corner,
            [self.scale[0].of(size[0]), self.scale[1].of(size[1])],
        )
    }
}

impl Projector {
    pub fn new(virtual_screen: [u16; 2]) -> Projector {
        let mut frame = PpuFrame::new();
        let unit = |size: u16| i32::from(size.clamp(1, 1023)) << 16;
        Projector {
            screen: [
                Scale::new(SCREEN_WIDTH, unit(virtual_screen[0])),
                Scale::new(SCREEN_HEIGHT, unit(virtual_screen[1])),
            ],
            keys: Vec::new(),
            order: Vec::new(),
            known: Vec::new(),
            sprites: Sprites::default(),
            fills: Fills::default(),
            texts: Texts::new(&mut frame),
            frame,
        }
    }

    pub fn frame(&self) -> &PpuFrame {
        &self.frame
    }

    pub fn frame_mut(&mut self) -> &mut PpuFrame {
        &mut self.frame
    }

    /// Projects `list` into the internal [`PpuFrame`] and returns a reference to it.
    pub fn project(
        &mut self,
        list: &DrawList,
        view: &View,
        background: Option<Color>,
    ) -> &PpuFrame {
        let [r, g, b] = background.map_or([10, 10, 16], Color::srgb);
        self.frame.set_cgram(0, rgb_to_bgr555(r, g, b));
        self.sprites.start();
        let screen = Map {
            scale: self.screen,
            origin: WorldPos::default(),
            middle: [0, 0],
            up: false,
            plain: self.screen.iter().all(|s| s.same),
        };
        let world = Map {
            scale: [Scale::new(SCREEN_HEIGHT / 2, view.half_height.raw()); 2],
            origin: view.center,
            middle: [i32::from(SCREEN_WIDTH / 2), i32::from(SCREEN_HEIGHT / 2)],
            up: true,
            plain: false,
        };
        self.sort(list);
        for i in 0..self.keys.len() {
            let index = self.order.get(i).map_or(i, |index| usize::from(*index));
            let map = match list.space(index) {
                Space::Screen => &screen,
                Space::World => &world,
            };
            self.item(list, index, map);
        }
        self.frame.end_sprites(usize::from(self.sprites.count));
        self.fills.end(&mut self.frame);
        self.texts.end(&mut self.frame);
        &self.frame
    }

    /// Finds the order in which Linterna draws the items: by space and layer, and then as the game gave them. It stays
    /// empty when that is how the game gave them all. Most pictures have the same items as the one before.
    fn sort(&mut self, list: &DrawList) {
        let count = list.items().len().min(usize::from(u16::MAX));
        let mut same = self.keys.len() == count;
        self.keys.resize(count, 0);
        let (mut sorted, mut last) = (true, 0);
        for (i, ((_, _, item), known)) in list.items().iter().zip(&mut self.keys).enumerate() {
            // The layer as a number that grows with it.
            let layer = item_layer(item) as u8 ^ 0x80;
            let key = u16::from_le_bytes([layer, list.space(i) as u8]);
            same &= key == *known;
            sorted &= key >= last;
            last = key;
            *known = key;
        }
        if same {
            return;
        }
        self.order.clear();
        if !sorted {
            let keys = &self.keys;
            self.order.extend(0..count as u16);
            self.order
                .sort_unstable_by_key(|i| (keys[usize::from(*i)], *i));
        }
    }

    fn item(&mut self, list: &DrawList, index: usize, map: &Map) {
        let item = &list.items()[index].2;
        let scaled = |half: Vec2Fx, scale: Vec2Fx| {
            Vec2Fx::new(half.x.mul(scale.x).abs(), half.y.mul(scale.y).abs())
        };
        match item {
            DrawItem::Text {
                pos,
                text,
                color,
                align,
                max_width,
                ..
            }
            | DrawItem::StyledText {
                pos,
                text,
                color,
                align,
                max_width,
                ..
            } if color.rgba().a != 0 => {
                let width = max_width.map(|w| map.scale[0].of(w.raw()));
                self.texts.add(text, map.point(pos), *color, *align, width);
            }
            DrawItem::Number {
                pos, value, color, ..
            } if color.rgba().a != 0 => {
                let [x, y] = map.point(pos);
                let digits = format!("{value}");
                self.texts
                    .add(&digits, [x, y - 4], *color, Align::Center, None);
            }
            DrawItem::Fill {
                center,
                half,
                shape,
                color,
                layer,
                ..
            } => {
                let (shape, behind) = match shape {
                    FillShape::Rect => (Art::Rect, *layer < 0),
                    FillShape::Ellipse => (Art::Ellipse, false),
                };
                self.shape(map, center, *half, shape, *color, behind);
            }
            DrawItem::Rect {
                center,
                half,
                color,
            } => {
                self.shape(map, center, *half, Art::Rect, color.rgba(), false);
            }
            DrawItem::RectEx {
                center,
                half,
                scale,
                color,
                ..
            } => {
                self.shape(
                    map,
                    center,
                    scaled(*half, *scale),
                    Art::Rect,
                    color.rgba(),
                    false,
                );
            }
            DrawItem::Circle {
                center,
                radius,
                color,
            } => {
                let half = Vec2Fx::new(radius.abs(), radius.abs());
                self.shape(map, center, half, Art::Ellipse, color.rgba(), false);
            }
            DrawItem::Sprite {
                center,
                half,
                sprite,
                frame,
                flip_x,
                tint,
                ..
            } => {
                let flash = list.flash(index);
                let simple = map.plain && center.chunk == [0, 0] && flash.is_none();
                if simple && self.again(index, item) {
                    return;
                }
                let look = look(*sprite, *frame, [*flip_x, false]);
                let shown = self.sprite(map, center, *half, look, *tint, flash);
                if self.known.len() <= index {
                    self.known.resize_with(index + 1, || None);
                }
                self.known[index] = (simple && shown).then_some(Known {
                    sprite: *sprite,
                    frame: *frame,
                    flip_x: *flip_x,
                    tint: *tint,
                    half: *half,
                    image: self.sprites.last,
                });
            }
            DrawItem::SpriteRect {
                center,
                half,
                sprite,
                frame,
                source,
                flip_x,
                tint,
                ..
            } => {
                let mut look = look(*sprite, *frame, [*flip_x, false]);
                look.source = Some(*source);
                self.sprite(map, center, *half, look, *tint, list.flash(index));
            }
            DrawItem::SpriteEx {
                center,
                half,
                scale,
                sprite,
                frame,
                flip_x,
                flip_y,
                tint,
                ..
            } => {
                let look = look(*sprite, *frame, [*flip_x, *flip_y]);
                let half = scaled(*half, *scale);
                self.sprite(map, center, half, look, *tint, list.flash(index));
            }
            _ => {}
        }
    }

    /// Shows a sprite that was the same item of the last picture, less than a chunk from the corner of the screen.
    fn again(&mut self, index: usize, item: &DrawItem) -> bool {
        if core::mem::take(&mut self.sprites.moved) {
            self.known.clear();
        }
        let DrawItem::Sprite {
            center,
            half,
            sprite,
            frame,
            flip_x,
            tint,
            ..
        } = item
        else {
            return false;
        };
        let Some(Some(known)) = self.known.get(index) else {
            return false;
        };
        if known.sprite != *sprite
            || known.frame != *frame
            || known.half != *half
            || known.flip_x != *flip_x
            || known.tint != *tint
        {
            return false;
        }
        let corner = |i: usize, half: Fx| {
            nearest_pixel(center.local[i].raw().wrapping_sub(half.raw())) as u16
        };
        let corner = [corner(0, half.x), corner(1, half.y)];
        self.sprites.place(&mut self.frame, known.image, corner);
        true
    }

    fn sprite(
        &mut self,
        map: &Map,
        center: &WorldPos,
        half: Vec2Fx,
        mut look: Look,
        tint: Color,
        flash: Option<Rgba>,
    ) -> bool {
        let tint = if tint == Color::White {
            Rgba::rgb(255, 255, 255)
        } else {
            tint.rgba()
        };
        let ([x, y], [w, h]) = map.image(center, half);
        if tint.a == 0 || outside([x, y, x + w, y + h]) || w > 256 || h > 256 {
            return false;
        }
        look.size = [w as u16, h as u16];
        look.tint = [packed(Rgba { a: 255, ..tint }), flash.map_or(0, packed)];
        self.sprites.show(&mut self.frame, &look, [x, y]);
        true
    }

    /// Draws a shape as a sprite if it is small, or else on BG1, which is `behind` all sprites.
    fn shape(
        &mut self,
        map: &Map,
        center: &WorldPos,
        half: Vec2Fx,
        shape: Art,
        color: Rgba,
        behind: bool,
    ) {
        let area = map.area(center, half);
        if color.a == 0 || outside(area) {
            return;
        }
        let bgr = rgb_to_bgr555(color.r, color.g, color.b);
        let [x0, y0, x1, y1] = area;
        let (w, h) = (x1 - x0, y1 - y0);
        if behind || w > 16 || h > 16 || self.sprites.count >= 120 {
            self.fills.now.push(Fill {
                area,
                color: bgr,
                ellipse: shape == Art::Ellipse,
            });
            return;
        }
        let look = Look {
            art: shape,
            size: [w as u16, h as u16],
            tint: [u32::from(bgr), 0],
            flips: [false, false],
            source: None,
        };
        self.sprites.show(&mut self.frame, &look, [x0, y0]);
    }
}

fn look(sprite: SpriteId, frame: u16, flips: [bool; 2]) -> Look {
    Look {
        art: Art::Sprite(sprite, frame),
        size: [0, 0],
        tint: [0, 0],
        flips,
        source: None,
    }
}

/// Whether nothing of an area is on the screen.
fn outside([x0, y0, x1, y1]: [i32; 4]) -> bool {
    let (right, bottom) = (i32::from(SCREEN_WIDTH), i32::from(SCREEN_HEIGHT));
    x1 <= x0 || y1 <= y0 || x1 <= 0 || y1 <= 0 || x0 >= right || y0 >= bottom
}

fn item_layer(item: &DrawItem) -> i8 {
    match item {
        DrawItem::Sprite { layer, .. }
        | DrawItem::SpriteRect { layer, .. }
        | DrawItem::SpriteEx { layer, .. }
        | DrawItem::Text { layer, .. }
        | DrawItem::StyledText { layer, .. }
        | DrawItem::Fill { layer, .. }
        | DrawItem::Target { layer, .. }
        | DrawItem::Video { layer, .. }
        | DrawItem::Polygon { layer, .. }
        | DrawItem::Polyline { layer, .. }
        | DrawItem::Mesh { layer, .. } => *layer,
        _ => 0,
    }
}
