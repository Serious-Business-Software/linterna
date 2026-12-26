//! Where things land: positions in the world or on the screen to pixels, in whole numbers.

use fixed::{CHUNK_SHIFT, Fx, Vec2Fx, WorldPos};
use game::View;

/// The furthest a position is told from the camera, in chunks: far past any view, and safe from overflow.
const FAR: i64 = 1 << 12;

/// How finely shapes are placed: the parts of a pixel.
pub(crate) const FINE: i32 = 16;

/// One axis: `mul / div` pixels a raw unit.
#[derive(Clone, Copy, Debug)]
struct Axis {
    mul: i64,
    div: i64,
    /// The chunk positions are counted from, and how far past a whole pixel it starts, in `1 / div` pixels.
    chunk: i32,
    rest: i64,
    /// The pixel the count starts from, and whether pixels run against the axis, as they do for y in the world.
    origin: i64,
    flip: bool,
    /// Where the world's own pixel 0 is, modulo 8.
    anchor: i32,
}

impl Axis {
    /// The view of `span` units around `center` on `size` pixels, `per` of which make `units` raw units.
    fn world(center: (i32, Fx), size: i64, per: i64, units: i64, flip: bool) -> Axis {
        let start = (i128::from(center.0) << CHUNK_SHIFT) * i128::from(per);
        let units = i128::from(units.max(1));
        let mut axis = Axis {
            mul: per,
            div: units as i64,
            chunk: center.0,
            rest: start.rem_euclid(units) as i64,
            origin: 0,
            flip,
            anchor: 0,
        };
        // The camera is brought to a whole pixel first, so it moves everything by the same amount.
        let camera = axis.count(center.0, i64::from(center.1.raw()), 1);
        axis.origin = size / 2 + if flip { camera } else { -camera };
        let whole = (start.div_euclid(units) & 7) as i64;
        axis.anchor = ((axis.origin + if flip { whole } else { -whole }) & 7) as i32;
        axis
    }

    /// The nearest `1 / fine` pixel, half up, counted along the axis.
    fn count(&self, chunk: i32, raw: i64, fine: i64) -> i64 {
        let chunks = (i64::from(chunk) - i64::from(self.chunk)).clamp(-FAR, FAR);
        let at = self.rest + ((chunks << CHUNK_SHIFT) + raw) * self.mul;
        (at * fine * 2 + self.div).div_euclid(self.div * 2)
    }

    fn at(&self, chunk: i32, raw: i64, fine: i64) -> i32 {
        let count = self.count(chunk, raw, fine);
        let pixel = self.origin * fine + if self.flip { -count } else { count };
        // Anything this far is off any screen, and the arithmetic after it cannot overflow.
        pixel.clamp(-(1 << 24), 1 << 24) as i32
    }
}

/// How one space maps to pixels.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place([Axis; 2]);

impl Place {
    /// The world as `view` shows it: exactly twice its half height from top to bottom.
    pub fn world(view: &View, size: [u16; 2]) -> Place {
        let ([w, h], c) = (size.map(i64::from), view.center.rebase());
        let units = 2 * i64::from(view.half_height.raw());
        Place([
            Axis::world((c.chunk[0], c.local[0]), w, h, units, false),
            Axis::world((c.chunk[1], c.local[1]), h, h, units, true),
        ])
    }

    /// The screen, one unit a pixel from the top left.
    pub fn screen() -> Place {
        Place(
            [Axis {
                mul: 1,
                div: i64::from(Fx::ONE.raw()),
                chunk: 0,
                rest: 0,
                origin: 0,
                flip: false,
                anchor: 0,
            }; 2],
        )
    }

    /// The pixel edge nearest to `offset` from `pos`, along x (0) or y (1).
    pub fn edge(&self, axis: usize, pos: &WorldPos, offset: i64) -> i32 {
        let raw = i64::from(pos.local[axis].raw()) + offset;
        self.0[axis].at(pos.chunk[axis], raw, 1)
    }

    /// The box `half` around `center` as left, top, right and bottom, each edge rounded on its own.
    pub fn rect(&self, center: &WorldPos, half: Vec2Fx) -> [i32; 4] {
        let [hx, hy] = [half.x, half.y].map(|v| i64::from(v.raw()));
        let (y0, y1) = (self.edge(1, center, -hy), self.edge(1, center, hy));
        let (top, bottom) = if self.0[1].flip { (y1, y0) } else { (y0, y1) };
        [
            self.edge(0, center, -hx),
            top,
            self.edge(0, center, hx),
            bottom,
        ]
    }

    /// `offset` from `origin` in parts of a pixel.
    pub fn fine(&self, origin: &WorldPos, offset: Vec2Fx) -> [i32; 2] {
        let at = |axis: usize, offset: Fx| {
            let raw = i64::from(origin.local[axis].raw()) + i64::from(offset.raw());
            self.0[axis].at(origin.chunk[axis], raw, i64::from(FINE))
        };
        [at(0, offset.x), at(1, offset.y)]
    }

    /// A length in parts of a pixel.
    pub fn length(&self, length: Fx) -> i64 {
        i64::from(length.raw()) * self.0[0].mul * i64::from(FINE) / self.0[0].div
    }

    /// How far to go along y to go `by` upwards.
    pub fn up_raw(&self, by: i64) -> i64 {
        if self.0[1].flip { by } else { -by }
    }

    pub fn up(&self, by: Fx) -> Fx {
        if self.0[1].flip { by } else { by.neg() }
    }

    /// A pixel where the patterns of this space start, so they stay still on it.
    pub fn anchor(&self) -> [i32; 2] {
        self.0.map(|axis| axis.anchor)
    }
}
