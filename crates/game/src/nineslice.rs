//! Nine-slice panels: a sprite frame stretched to any size without distorting its corners.

use crate::prelude::*;
use crate::{Color, DrawItem, SourceRect, SpriteId, WorldPos};
use fixed::Fx;
use fixed::Vec2Fx;

/// The fixed corner sizes of a nine-slice frame, in source pixels.
///
/// `frame` is the whole frame's size, `columns` the left and right corner widths, and
/// `rows` the top and bottom corner heights. A corner larger than its frame side is
/// reduced proportionally, as is a destination panel smaller than its corners, so the
/// pieces always tile the frame and the panel without gaps or overlap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NineSlice {
    pub frame: [u16; 2],
    pub columns: [u16; 2],
    pub rows: [u16; 2],
}

/// One of the nine pieces: the part of the source frame to sample and the piece's
/// rectangle (top-left, size) within the panel, both in raw fixed-point units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NineSlicePiece {
    pub source: SourceRect,
    pub dest: [Fx; 4],
}

impl NineSlice {
    pub const fn new(frame: [u16; 2], columns: [u16; 2], rows: [u16; 2]) -> NineSlice {
        NineSlice {
            frame,
            columns,
            rows,
        }
    }

    /// The nine pieces for a panel of `size`, row by row from the top-left. Corners keep the
    /// inset size while the edges and centre stretch to the panel.
    pub fn pieces(&self, size: Vec2Fx) -> [NineSlicePiece; 9] {
        let width = i64::from(size.x.raw().max(0));
        let height = i64::from(size.y.raw().max(0));
        // Destination insets are source pixels in fixed-point units; source insets are pixels.
        let columns = self.columns.map(|n| i64::from(n) << 16);
        let rows = self.rows.map(|n| i64::from(n) << 16);
        let dest = [split(width, columns), split(height, rows)];
        let frame = self.frame.map(i64::from);
        let source = [
            split(frame[0], self.columns.map(i64::from)),
            split(frame[1], self.rows.map(i64::from)),
        ];
        core::array::from_fn(|i| {
            let (col, row) = (i % 3, i / 3);
            NineSlicePiece {
                source: SourceRect::new(
                    source[0][col] as u16,
                    source[1][row] as u16,
                    (source[0][col + 1] - source[0][col]) as u16,
                    (source[1][row + 1] - source[1][row]) as u16,
                ),
                dest: [
                    Fx(dest[0][col] as i32),
                    Fx(dest[1][row] as i32),
                    Fx((dest[0][col + 1] - dest[0][col]) as i32),
                    Fx((dest[1][row + 1] - dest[1][row]) as i32),
                ],
            }
        })
    }

    /// The nine sprite pieces of a panel whose top-left corner is `top_left`, with full size
    /// `size`. Pieces with an empty source or destination are left out.
    pub fn items(
        &self,
        top_left: Vec2Fx,
        size: Vec2Fx,
        sprite: SpriteId,
        frame: u16,
        tint: Color,
        layer: i8,
    ) -> Vec<DrawItem> {
        let mut out = Vec::with_capacity(9);
        for piece in self.pieces(size) {
            let [x, y, w, h] = piece.dest;
            if w <= Fx::ZERO || h <= Fx::ZERO || piece.source.w == 0 || piece.source.h == 0 {
                continue;
            }
            let centre = Vec2Fx::new(
                top_left.x.add(x).add(Fx(w.raw() / 2)),
                top_left.y.add(y).add(Fx(h.raw() / 2)),
            );
            out.push(DrawItem::SpriteRect {
                center: WorldPos::from_units(centre.x, centre.y),
                half: Vec2Fx::new(Fx(w.raw() / 2), Fx(h.raw() / 2)),
                sprite,
                frame,
                source: piece.source,
                flip_x: false,
                tint,
                layer,
            });
        }
        out
    }
}

/// The edges `[0, a, total - b, total]` of an axis split by two insets. Insets that do not
/// fit shrink proportionally, with the first taking the floor of the shared space.
fn split(total: i64, insets: [i64; 2]) -> [i64; 4] {
    let total = total.max(0);
    let [first, second] = insets.map(|n| n.max(0));
    if first + second <= total {
        return [0, first, total - second, total];
    }
    let sum = first + second;
    let first = (i128::from(first) * i128::from(total) / i128::from(sum)) as i64;
    [0, first, total - first, total]
}
