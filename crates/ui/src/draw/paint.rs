//! The drawing primitives every widget is made of: flat fills, borders, rings, nine-slices, sprites and text, each
//! pushed in `Space::Screen` with the next UI draw id and `snap` set (Fixed rule 17).

use crate::{Style, Theme};
use fixed::{Fx, Vec2Fx, WorldPos};
use game::text::{Align, FontId};
use game::{
    ClipRect, Color, DrawIds, DrawItem, DrawList, FillShape, NineSlice, Rgba, Space, SpriteId,
};

/// A rectangle in whole virtual pixels, `[x, y, w, h]`.
pub(crate) type Px = [i32; 4];

/// Every palette colour text can be drawn in (the renderer draws text in palette colours only).
const PALETTE: [Color; 12] = [
    Color::White,
    Color::Gray,
    Color::Red,
    Color::Orange,
    Color::Yellow,
    Color::Green,
    Color::Cyan,
    Color::Blue,
    Color::Purple,
    Color::Pink,
    Color::Black,
    Color::Dim,
];

/// The palette colour nearest `c` in sRGB (squared distance, the first on a tie); `Clear` when `c` is invisible.
pub fn text_color(c: Rgba) -> Color {
    if c.a == 0 {
        return Color::Clear;
    }
    let distance = |p: &Color| {
        let [r, g, b] = p.srgb();
        let d = |a: u8, b: u8| (i32::from(a) - i32::from(b)).pow(2);
        d(r, c.r) + d(g, c.g) + d(b, c.b)
    };
    PALETTE
        .iter()
        .copied()
        .min_by_key(distance)
        .unwrap_or(Color::White)
}

fn fx(px: i32) -> Fx {
    Fx(px << 16)
}

/// `r` as a clip rectangle, its edges held to the range a clip can name.
pub(crate) fn clip_of(r: Px) -> ClipRect {
    let at = |v: i32| v.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
    let size = |v: i32| v.clamp(0, i32::from(u16::MAX)) as u16;
    ClipRect::new(at(r[0]), at(r[1]), size(r[2]), size(r[3]))
}

/// Pushes items in one layer and clip, with consecutive ids.
pub(crate) struct Painter<'a> {
    pub out: &'a mut DrawList,
    pub ids: DrawIds,
    pub layer: i8,
    /// The viewport the items are cut to, for widgets inside a scroll area.
    pub clip: Option<ClipRect>,
    pub theme: &'a Theme,
    /// How far down the items move, in whole virtual pixels, and how opaque fills are, for tweens. Text and
    /// sprites, which draw in palette colours, show only from half opacity.
    pub shift: i32,
    pub alpha: f32,
}

impl Painter<'_> {
    pub fn push(&mut self, item: DrawItem) {
        let id = self.ids.one();
        match self.clip {
            Some(c) => {
                let y =
                    (i32::from(c.y) + self.shift).clamp(i32::from(i16::MIN), i32::from(i16::MAX));
                let clip = ClipRect::new(c.x, y as i16, c.w, c.h);
                self.out.push_clipped(id, true, item, clip)
            }
            None => self.out.push_in(Space::Screen, id, true, item),
        }
    }

    /// A flat rectangle; nothing when it is empty or invisible.
    pub fn fill(&mut self, r: Px, mut color: Rgba) {
        color.a = (f32::from(color.a) * self.alpha.clamp(0.0, 1.0)).round() as u8;
        if r[2] <= 0 || r[3] <= 0 || color.a == 0 {
            return;
        }
        let r = [r[0], r[1] + self.shift, r[2], r[3]];
        let half = Vec2Fx::new(Fx(r[2] << 15), Fx(r[3] << 15));
        let center = WorldPos::from_units(fx(r[0]).add(half.x), fx(r[1]).add(half.y));
        let (shape, layer) = (FillShape::Rect, self.layer);
        self.push(DrawItem::Fill {
            center,
            half,
            shape,
            color,
            layer,
        });
    }

    /// Four strips `width` wide just inside `r`: top, bottom, left, right.
    pub fn border(&mut self, r: Px, width: i32, color: Rgba) {
        let [x, y, w, h] = r;
        let t = width.min(w / 2).min(h / 2);
        if t <= 0 {
            return;
        }
        self.fill([x, y, w, t], color);
        self.fill([x, y + h - t, w, t], color);
        self.fill([x, y + t, t, h - 2 * t], color);
        self.fill([x + w - t, y + t, t, h - 2 * t], color);
    }

    /// Four strips `width` wide just outside `r`, the focus ring's shape.
    pub fn ring(&mut self, r: Px, width: i32, color: Rgba) {
        let [x, y, w, h] = r;
        let t = width;
        self.border([x - t, y - t, w + 2 * t, h + 2 * t], t, color);
    }

    /// A widget's box in `style`: its nine-slice sprite when the atlas has it (else its fill), then its border.
    pub fn frame(&mut self, r: Px, style: &Style) {
        let sprite = style.sprite.as_deref();
        match sprite.and_then(|name| self.theme.atlas()?.sprite(name)) {
            Some(sprite) => self.nine_slice(r, sprite),
            None => {
                if let Some(fill) = style.fill {
                    self.fill(r, fill);
                }
            }
        }
        if let Some(border) = style.border {
            self.border(r, i32::from(style.border_width), border);
        }
    }

    /// Frame 0 of `sprite` as a nine-slice over `r`, its corners a third of the frame.
    fn nine_slice(&mut self, r: Px, sprite: SpriteId) {
        let Some(frame) = sprite.rect(0) else {
            return;
        };
        if self.alpha < 0.5 {
            return;
        }
        let (w, h) = (frame.w, frame.h);
        let r = [r[0], r[1] + self.shift, r[2], r[3]];
        let slice = NineSlice::new([w, h], [w / 3; 2], [h / 3; 2]);
        let at = Vec2Fx::new(fx(r[0]), fx(r[1]));
        let size = Vec2Fx::new(fx(r[2]), fx(r[3]));
        for item in slice.items(at, size, sprite, 0, Color::White, self.layer) {
            self.push(item);
        }
    }

    /// `frame` of `sprite` stretched over `r`.
    pub fn sprite(&mut self, r: Px, sprite: SpriteId, frame: u16) {
        if r[2] <= 0 || r[3] <= 0 || self.alpha < 0.5 {
            return;
        }
        let r = [r[0], r[1] + self.shift, r[2], r[3]];
        let half = Vec2Fx::new(Fx(r[2] << 15), Fx(r[3] << 15));
        let center = WorldPos::from_units(fx(r[0]).add(half.x), fx(r[1]).add(half.y));
        self.push(DrawItem::Sprite {
            center,
            half,
            sprite,
            frame,
            flip_x: false,
            tint: Color::White,
            layer: self.layer,
        });
    }

    /// One line of text in the default font at `px`, its top-left at `(x, y)`.
    pub fn text(&mut self, x: i32, y: i32, text: &str, px: u16, color: Rgba) {
        if text.is_empty() || self.alpha < 0.5 {
            return;
        }
        self.push(DrawItem::Text {
            pos: WorldPos::from_units(fx(x), fx(y + self.shift)),
            text: text.to_string(),
            font: FontId::DEFAULT,
            px,
            color: text_color(color),
            align: Align::Left,
            max_width: None,
            layer: self.layer,
        });
    }
}
