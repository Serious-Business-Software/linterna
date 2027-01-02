//! Which boxes a camera can see, so that a renderer can leave the others out.
//!
//! A graphics card drops every triangle that is wholly behind one side of the view. A box that is wholly behind a side
//! therefore holds nothing to draw, and leaving it out changes no pixel. All tests here lean to "seen": they allow for
//! the rounding of a graphics card, and whatever is not a finite number is seen.

use crate::frame3d::BoneMat3x4;

/// More than the rounding of a chain of single-precision products and sums, as a share of the sizes that went into it.
const ROUNDING: f64 = 1e-5;

/// A box along the axes of an item's own space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box3 {
    pub middle: [f32; 3],
    pub half: [f32; 3],
}

impl Box3 {
    /// For what has no known place. It is always seen.
    pub const EVERYWHERE: Box3 = Box3 {
        middle: [0.0; 3],
        half: [f32::INFINITY; 3],
    };

    /// The smallest box around some points, or `None` when there are none.
    pub fn around(points: impl IntoIterator<Item = [f32; 3]>) -> Option<Box3> {
        let mut points = points.into_iter();
        let first = points.next()?;
        let (mut low, mut high, mut finite) = (first, first, first.iter().all(|v| v.is_finite()));
        for p in points {
            for k in 0..3 {
                finite &= p[k].is_finite();
                low[k] = low[k].min(p[k]);
                high[k] = high[k].max(p[k]);
            }
        }
        Some(if finite {
            Box3::between(low, high)
        } else {
            Box3::EVERYWHERE
        })
    }

    fn between(low: [f32; 3], high: [f32; 3]) -> Box3 {
        let middle = [0, 1, 2].map(|k| low[k] * 0.5 + high[k] * 0.5);
        let half = [0, 1, 2].map(|k| (high[k] - middle[k]).max(middle[k] - low[k]));
        Box3 { middle, half }
    }

    fn is_finite(&self) -> bool {
        self.middle.iter().chain(&self.half).all(|v| v.is_finite())
    }

    /// The smallest box around both.
    pub fn with(self, other: Box3) -> Box3 {
        if !self.is_finite() || !other.is_finite() {
            return Box3::EVERYWHERE;
        }
        let end = |b: &Box3, k: usize, side: f32| b.middle[k] + side * b.half[k];
        let low = [0, 1, 2].map(|k| end(&self, k, -1.0).min(end(&other, k, -1.0)));
        let high = [0, 1, 2].map(|k| end(&self, k, 1.0).max(end(&other, k, 1.0)));
        Box3::between(low, high)
    }

    /// The box with this much more room on both sides along each axis.
    pub fn grown(self, by: [f32; 3]) -> Box3 {
        Box3 {
            half: [0, 1, 2].map(|k| self.half[k] + by[k]),
            ..self
        }
    }

    /// Where a draw with this matrix (columns, as the shaders have it) puts the box.
    pub fn placed(&self, model: &[[f32; 4]; 4]) -> PlacedBox {
        let m = model.map(|column| column.map(f64::from));
        let (c, h) = (self.middle.map(f64::from), self.half.map(f64::from));
        PlacedBox {
            middle: [0, 1, 2].map(|r| m[3][r] + (0..3).map(|k| m[k][r] * c[k]).sum::<f64>()),
            axes: [0, 1, 2].map(|k| [0, 1, 2].map(|r| m[k][r] * h[k])),
            size: [0, 1, 2].map(|r| {
                let sum = |k: usize| m[k][r].abs() * (c[k].abs() + h[k]);
                m[3][r].abs() + (0..3).map(sum).sum::<f64>()
            }),
        }
    }

    /// A box around this one moved by a bone (rows of three axes and a move).
    fn posed(&self, bone: &BoneMat3x4) -> Box3 {
        let mut out = Box3 {
            middle: [0.0; 3],
            half: [0.0; 3],
        };
        for (r, row) in bone.iter().enumerate() {
            let sum = |f: &dyn Fn(usize) -> f32| (0..3).map(f).sum::<f32>();
            let size = sum(&|k| row[k].abs() * (self.middle[k].abs() + self.half[k]));
            out.middle[r] = row[3] + sum(&|k| row[k] * self.middle[k]);
            out.half[r] =
                sum(&|k| row[k].abs() * self.half[k]) + ROUNDING as f32 * (size + row[3].abs());
        }
        out
    }
}

/// A box as a draw puts it, relative to the camera: it may be turned and slanted.
#[derive(Clone, Copy, Debug)]
pub struct PlacedBox {
    middle: [f64; 3],
    /// From the middle to three of its sides.
    axes: [[f64; 3]; 3],
    /// The sizes that went into each coordinate, which bound its rounding.
    size: [f64; 3],
}

impl PlacedBox {
    /// Whether a ball may touch the box. It may say so of one that passes a slanted box closely.
    pub fn meets_ball(&self, place: [f32; 3], radius: f32) -> bool {
        let past = [0, 1, 2].map(|r| {
            let half: f64 = self.axes.iter().map(|a| a[r].abs()).sum();
            let place = f64::from(place[r]);
            let rounding = ROUNDING * (self.size[r] + place.abs());
            ((self.middle[r] - place).abs() - half - rounding).max(0.0)
        });
        // `max` takes 0 over what is not a number, which meets.
        dot(past, past).sqrt() <= f64::from(radius)
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// One side of a view: the way in, and how far in the origin is.
#[derive(Clone, Copy, Debug)]
struct Side([f64; 3], f64);

impl Side {
    /// Whether every point within `reach` of the box is behind this side.
    fn hides(&self, b: &PlacedBox, reach: f64) -> bool {
        let Side(n, w) = *self;
        let toward: f64 = b.axes.iter().map(|&a| dot(n, a).abs()).sum();
        let room = reach * dot(n, n).sqrt();
        let rounding = ROUNDING * (dot(n.map(f64::abs), b.size) + w.abs());
        // Not a number compares as false, which is seen.
        dot(n, b.middle) + w + toward + room + rounding < 0.0
    }
}

/// What a camera, or a shadow map, can draw.
#[derive(Clone, Copy, Debug)]
pub struct ClipView {
    sides: [Side; 6],
    reach: f64,
}

impl ClipView {
    /// The view of a matrix (columns) that gives the `x`, `y`, `z` and `w` of WebGPU's clip space, where `z` starts at 0.
    pub fn new(view_proj: &[[f32; 4]; 4]) -> ClipView {
        ClipView::wider(view_proj, [0.0; 2], 0.0)
    }

    /// A view with room for things drawn a little beside their place: a share more to each side across and up, and
    /// everything within `reach`.
    pub fn wider(view_proj: &[[f32; 4]; 4], share: [f32; 2], reach: f32) -> ClipView {
        let row = |r: usize, k: usize| f64::from(view_proj[k][r]);
        let side = |edge: f64, axis: usize, sign: f64| {
            let at = |k: usize| edge * row(3, k) + sign * row(axis, k);
            Side([at(0), at(1), at(2)], at(3))
        };
        let [across, up] = share.map(|s| 1.0 + f64::from(s));
        ClipView {
            sides: [
                side(across, 0, 1.0),
                side(across, 0, -1.0),
                side(up, 1, 1.0),
                side(up, 1, -1.0),
                side(0.0, 2, 1.0),
                side(1.0, 2, -1.0),
            ],
            reach: f64::from(reach),
        }
    }

    pub fn sees(&self, b: &PlacedBox) -> bool {
        !self.sides.iter().any(|s| s.hides(b, self.reach))
    }

    /// Whether one side hides all of these points, and so everything between them.
    pub fn hides_all(&self, points: &[[f64; 3]]) -> bool {
        self.sides.iter().any(|&Side(n, w)| {
            let room = self.reach * dot(n, n).sqrt();
            points.iter().all(|&p| {
                let size = dot(n.map(f64::abs), p.map(f64::abs)) + w.abs();
                dot(n, p) + w + room + ROUNDING * size < 0.0
            })
        })
    }

    /// How deep a ball reaches into the view, by the side that it reaches past least, as a share of its radius: 1 from
    /// where its middle is inside, and 0 when the view does not reach it.
    pub fn ball_inside(&self, place: [f64; 3], radius: f64) -> f64 {
        let past = |&Side(n, w): &Side| {
            let length = dot(n, n).sqrt();
            // A view without an end has no side there.
            (length > 1e-12).then(|| (dot(n, place) + w) / length + self.reach)
        };
        let least = self.sides.iter().filter_map(past).fold(radius, f64::min);
        ((least + radius) / radius).clamp(0.0, 1.0)
    }
}

/// Which things can darken something that a camera sees.
#[derive(Clone, Copy, Debug)]
pub struct ShadowView {
    map: ClipView,
    camera: ClipView,
    /// The way the light goes.
    along: [f64; 3],
}

impl ShadowView {
    /// `map` is the matrix of the shadow map, and `along` the way the light goes, as a unit vector. A surface looks up
    /// to `aside` away from its own place for what is between it and the light.
    pub fn new(camera: ClipView, map: &[[f32; 4]; 4], along: [f32; 3], aside: f32) -> ShadowView {
        let camera = ClipView {
            reach: camera.reach + f64::from(aside),
            ..camera
        };
        ShadowView {
            map: ClipView::new(map),
            camera,
            along: along.map(f64::from),
        }
    }

    pub fn needs(&self, b: &PlacedBox) -> bool {
        // Behind a side of the view, with light that only leads further away from it.
        let misses = |s: &Side| {
            s.hides(b, self.camera.reach) && dot(s.0, self.along) < -1e-6 * dot(s.0, s.0).sqrt()
        };
        self.map.sees(b) && !self.camera.sides.iter().any(misses)
    }
}

/// Where the vertices of a part that bones move can be.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PosedBounds {
    /// For each bone of the part that moves vertices, a box around those.
    bones: Vec<(u8, Box3)>,
    /// A box around the vertices that no bone moves.
    loose: Option<Box3>,
    /// The smallest and largest sum of a vertex's weights, which rounding keeps from being 1.
    weights: Option<[f32; 2]>,
}

impl PosedBounds {
    /// From the place, the bones and the weights of each vertex.
    pub fn new(vertices: impl IntoIterator<Item = ([f32; 3], [u8; 4], [f32; 4])>) -> PosedBounds {
        let mut out = PosedBounds::default();
        let mut bones: Vec<Option<Box3>> = vec![None; 256];
        for (at, joints, weights) in vertices {
            let here = Box3::around([at]).unwrap_or(Box3::EVERYWHERE);
            let join = |b: &mut Option<Box3>| *b = Some(b.map_or(here, |b| b.with(here)));
            let sum: f32 = weights.iter().sum();
            // The shader leaves a vertex alone up to a sum of 0.0001.
            if sum <= 2e-4 {
                join(&mut out.loose);
            }
            if sum > 5e-5 {
                let [low, high] = out.weights.unwrap_or([sum; 2]);
                out.weights = Some([low.min(sum), high.max(sum)]);
                for (joint, weight) in joints.into_iter().zip(weights) {
                    if weight > 0.0 {
                        join(&mut bones[usize::from(joint)]);
                    }
                }
            }
        }
        let moved = bones.into_iter().zip(0..=u8::MAX);
        out.bones = moved.filter_map(|(b, joint)| Some((joint, b?))).collect();
        out
    }

    /// A box around the part as `bone` poses it, when morphs may have moved its vertices by up to `morph` along each axis
    /// before.
    pub fn posed(&self, bone: impl Fn(u8) -> BoneMat3x4, morph: [f32; 3]) -> Box3 {
        let boxes = self
            .bones
            .iter()
            .map(|(j, b)| b.grown(morph).posed(&bone(*j)));
        // A posed vertex is the sum of its bones' places for it, each times its weight: a point among them, times the sum.
        // Merge the endpoints in one pass. Reconstructing a center and
        // half-extents after every joint adds rounding and a dependency chain.
        let ends = boxes.flat_map(|b| {
            [
                [0, 1, 2].map(|i| b.middle[i] - b.half[i]),
                [0, 1, 2].map(|i| b.middle[i] + b.half[i]),
            ]
        });
        let hull = Box3::around(ends).map(|b| {
            let by = |s: f32| Box3 {
                middle: b.middle.map(|v| v * s),
                half: b.half.map(|v| v * s),
            };
            let [low, high] = self.weights.unwrap_or([1.0; 2]);
            by(low).with(by(high))
        });
        let loose = self.loose.map(|b| b.grown(morph));
        let all = [hull, loose].into_iter().flatten().reduce(Box3::with);
        all.unwrap_or(Box3::EVERYWHERE)
    }
}
