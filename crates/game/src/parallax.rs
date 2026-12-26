//! Background layers that scroll slower than the camera and repeat to cover the view.

use crate::prelude::*;
use crate::{Camera, View};
use fixed::{CHUNK_MASK, CHUNK_SHIFT, Fx, Vec2Fx, WorldPos};

/// The most copies a tiled layer makes per axis, so a tiny tile cannot ask for unbounded work.
const MAX_COPIES: i128 = 256;

/// A background image moving at `factor` of the camera's speed: 0 keeps it fixed to the
/// screen, 1 keeps it fixed in the world, and values between make it move slower.
///
/// The image's origin is a world point at factor 1 and a screen offset at factor 0;
/// [`Parallax::offset`] shifts it in either case. Tiling repeats the image with a period
/// of its full size on an axis, over enough copies to cover the whole view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parallax {
    factor: Fx,
    origin: Vec2Fx,
    offset: Vec2Fx,
    tile: [bool; 2],
}

impl Parallax {
    /// A layer at `factor` (`0..=1`, clamped) with its image centred on `origin`.
    pub const fn new(factor: Fx, origin: Vec2Fx) -> Parallax {
        let raw = if factor.0 < 0 {
            0
        } else if factor.0 > Fx::ONE.0 {
            Fx::ONE.0
        } else {
            factor.0
        };
        Parallax {
            factor: Fx(raw),
            origin,
            offset: Vec2Fx::ZERO,
            tile: [false; 2],
        }
    }

    /// Shifts the image by `offset` world units after the parallax placement.
    pub const fn offset(self, offset: Vec2Fx) -> Parallax {
        Parallax { offset, ..self }
    }

    /// Repeats the image on the chosen axes to cover the view.
    pub const fn tiled(self, tile: [bool; 2]) -> Parallax {
        Parallax { tile, ..self }
    }

    /// The world positions of the image copies for `camera`, each `size` full extents.
    /// Tiles come row by row, left to right; an untiled axis has exactly one copy.
    pub fn positions(&self, camera: &Camera, size: Vec2Fx) -> Vec<WorldPos> {
        let view = camera.view();
        let extents = view_extents(camera, &view);
        self.positions_over(&view, extents, size)
    }

    /// Like [`Parallax::positions`], but enough copies to cover the view on any screen shape from square to 32:9
    /// ([`cover_half_extents`]), not only the camera's viewport. The renderer shows more world on a wide phone or a
    /// tall tablet than the game's state knows of, so a layer drawn this way has no gaps at the edges there.
    pub fn covering(&self, camera: &Camera, size: Vec2Fx) -> Vec<WorldPos> {
        let view = camera.view();
        let cover = cover_half_extents(&view);
        let extents = [cover.x, cover.y].map(|v| i64::from(v.raw()));
        self.positions_over(&view, extents, size)
    }

    fn positions_over(&self, view: &View, extents: [i64; 2], size: Vec2Fx) -> Vec<WorldPos> {
        let center = raw(view.center);
        let origin = raw_vec(self.origin);
        let offset = raw_vec(self.offset);
        let factor = i128::from(self.factor.0);
        let size = raw_vec(size);

        let base = [0, 1].map(|i| base(center[i], origin[i], factor, offset[i]));
        let mut xs = vec![base[0]];
        let mut ys = vec![base[1]];
        if self.tile[0] {
            xs = copies(center[0], extents[0], size[0], base[0]);
        }
        if self.tile[1] {
            ys = copies(center[1], extents[1], size[1], base[1]);
        }

        let mut out = Vec::with_capacity(xs.len() * ys.len());
        for &y in &ys {
            for &x in &xs {
                out.push(world([x, y]));
            }
        }
        out
    }
}

/// The half extents of world that `view` shows on any screen from square to 32:9: the renderer keeps at least
/// 16:9 of the view's height in width, shows more width on wider screens and more height on taller ones.
pub fn cover_half_extents(view: &View) -> Vec2Fx {
    // Rounded up, so the cover is never a raw unit short of what the renderer shows.
    let scaled = |num: i64| {
        let raw = (i64::from(view.half_height.raw().max(0)) * num + 8) / 9;
        Fx(raw.min(i64::from(i32::MAX)) as i32)
    };
    Vec2Fx::new(scaled(32), scaled(16))
}

/// Where the image sits for a camera at `center`, in world raw units.
fn base(center: i64, origin: i64, factor: i128, offset: i64) -> i128 {
    (i128::from(origin) * factor + i128::from(center) * (i128::from(Fx::ONE.0) - factor))
        .div_euclid(i128::from(Fx::ONE.0))
        + i128::from(offset)
}

/// The copy centres on one axis that cover `[center - extent, center + extent]`.
fn copies(center: i64, extent: i64, size: i64, base: i128) -> Vec<i128> {
    if size <= 0 {
        return vec![base];
    }
    let size = i128::from(size);
    let half = size / 2;
    let center = i128::from(center);
    let extent = i128::from(extent);
    let mut first = (center - extent + half - base).div_euclid(size);
    let mut last = -((-(center + extent - half - base)).div_euclid(size));
    if last < first {
        return vec![base];
    }
    if last - first + 1 > MAX_COPIES {
        first = (first + last + 1 - MAX_COPIES) / 2;
        last = first + MAX_COPIES - 1;
    }
    (first..=last).map(|k| base + k * size).collect()
}

/// The visible half extents in world raw units, matching the renderer's camera: the half
/// width is at least 16/9 of the half height, and the half height grows with the aspect.
fn view_extents(camera: &Camera, view: &View) -> [i64; 2] {
    let half_h = i128::from(view.half_height.raw()).max(1);
    let [w, h] = camera.viewport().map(i128::from);
    let wide = half_h * w / h.max(1);
    let base = half_h * 16 / 9;
    let half_w = wide.max(base);
    let half_y = half_w * h / w.max(1);
    [half_w as i64, half_y as i64]
}

fn raw_vec(v: Vec2Fx) -> [i64; 2] {
    [i64::from(v.x.raw()), i64::from(v.y.raw())]
}

fn raw(pos: WorldPos) -> [i64; 2] {
    let pos = pos.rebase();
    core::array::from_fn(|i| {
        (i64::from(pos.chunk[i]) << CHUNK_SHIFT) + i64::from(pos.local[i].raw())
    })
}

fn world(raw: [i128; 2]) -> WorldPos {
    let min = i128::from(i32::MIN) << CHUNK_SHIFT;
    let max = (i128::from(i32::MAX) << CHUNK_SHIFT) + i128::from(CHUNK_MASK);
    let raw = raw.map(|value| value.clamp(min, max) as i64);
    WorldPos {
        chunk: raw.map(|value| (value >> CHUNK_SHIFT) as i32),
        local: raw.map(|value| Fx((value & i64::from(CHUNK_MASK)) as i32)),
    }
}
