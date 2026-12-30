//! [`Shape3`]: a shape as a value.

use crate::join::{How, Join, Sample};
use crate::raw;
use crate::solid::Solid;
use alloc::vec::Vec;
use fixed::{Aabb3, Fx, QuatFx, Vec3Fx};
use serde::{Deserialize, Serialize};

/// One solid, where it stands and what it is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Part {
    solid: Solid,
    #[serde(with = "raw::vec3")]
    at: Vec3Fx,
    #[serde(with = "raw::quat", default, skip_serializing_if = "straight")]
    turn: QuatFx,
    #[serde(default)]
    material: u8,
}

/// The lowest and the highest corner of a box, in raw units.
pub(crate) type Bounds = [[i64; 3]; 2];

fn straight(turn: &QuatFx) -> bool {
    *turn == QuatFx::IDENTITY
}

impl Part {
    fn bounds(&self) -> Option<Bounds> {
        let mut bounds = self.solid.bounds()?;
        if !straight(&self.turn) {
            // A box around a ball that the solid turns in.
            let reach = (0..3).map(|i| bounds[1][i].max(-bounds[0][i])).sum::<i64>();
            bounds = [[-reach; 3], [reach; 3]];
        }
        let at = [self.at.x, self.at.y, self.at.z].map(|c| i64::from(c.0));
        Some(bounds.map(|corner| [0, 1, 2].map(|i| corner[i] + at[i])))
    }

    fn sample(&self, p: Vec3Fx) -> Sample {
        let mut from = p.sub_sat(self.at);
        if !straight(&self.turn) {
            from = self.turn.conjugate().rotate(from);
        }
        (self.solid.distance(from), self.material)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Node {
    Part(Part),
    Join(Join),
    /// Changes the shape before it: larger by `by`, with round corners.
    Grown {
        #[serde(with = "raw::blend")]
        by: Fx,
    },
    /// Leaves only a wall of the shape before it, measured inward from its surface.
    Shell {
        #[serde(with = "raw::blend")]
        wall: Fx,
    },
}

/// The sample of a shape after [`Node::Grown`] or [`Node::Shell`]. Neither changes faster than the shape does.
fn changed(node: &Node, (d, material): Sample) -> Sample {
    let d = match *node {
        Node::Grown { by } => d.sub_sat(by),
        Node::Shell { wall } => d.max(Fx::ZERO.sub_sat(d.add_sat(wall))),
        Node::Part(_) | Node::Join(_) => d,
    };
    (d, material)
}

/// A smooth 3D shape made from formulas, in metres: solids, and how they are joined. It is a value: clone it, keep it
/// in a state, save it, or write it in a level file, where every number is its raw Q16.16 integer (`65536` is one).
///
/// Sizes below zero count as zero, which leaves nothing solid.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<Node>", into = "Vec<Node>")]
pub struct Shape3 {
    /// Each join stands after the two shapes it takes, and each change after its one. Moving, turning and scaling change the parts themselves, so
    /// they cost nothing when a distance is asked.
    nodes: Vec<Node>,
}

impl TryFrom<Vec<Node>> for Shape3 {
    type Error = &'static str;

    fn try_from(nodes: Vec<Node>) -> Result<Shape3, &'static str> {
        let mut open = 0usize;
        for node in &nodes {
            open = match node {
                Node::Part(_) => open + 1,
                Node::Join(_) if open >= 2 => open - 1,
                Node::Join(_) => return Err("a join needs two shapes before it"),
                Node::Grown { .. } | Node::Shell { .. } if open >= 1 => open,
                _ => return Err("a change needs a shape before it"),
            };
        }
        match open {
            1 => Ok(Shape3 { nodes }),
            0 => Err("a shape needs at least one part"),
            _ => Err("parts are left over that no join takes"),
        }
    }
}

impl From<Shape3> for Vec<Node> {
    fn from(shape: Shape3) -> Vec<Node> {
        shape.nodes
    }
}

fn size(v: Fx) -> Fx {
    v.max(Fx::ZERO)
}

impl Shape3 {
    fn of(at: Vec3Fx, solid: Solid) -> Shape3 {
        let (turn, material) = (QuatFx::IDENTITY, 0);
        let part = Part {
            solid,
            at,
            turn,
            material,
        };
        Shape3 {
            nodes: [Node::Part(part)].into(),
        }
    }

    /// A ball around the zero point.
    pub fn ball(radius: Fx) -> Shape3 {
        let radius = size(radius);
        Shape3::of(Vec3Fx::ZERO, Solid::Ball { radius })
    }

    /// A block around the zero point, `half` of its size to each side. `round` is the radius of its edges and corners,
    /// at most the smallest half; the block keeps its size.
    pub fn block(half: Vec3Fx, round: Fx) -> Shape3 {
        let half = Vec3Fx::new(size(half.x), size(half.y), size(half.z));
        let round = size(round).min(half.x).min(half.y).min(half.z);
        Shape3::of(Vec3Fx::ZERO, Solid::Block { half, round })
    }

    /// Every point within `radius` of the line from `a` to `b`: a tunnel, or the way a drill went.
    pub fn capsule(a: Vec3Fx, b: Vec3Fx, radius: Fx) -> Shape3 {
        let (along, radius) = (b.sub_sat(a), size(radius));
        Shape3::of(a, Solid::Capsule { along, radius })
    }

    /// Everything below `height`.
    pub fn ground(height: Fx) -> Shape3 {
        Shape3::of(Vec3Fx::new(Fx::ZERO, height, Fx::ZERO), Solid::Ground)
    }

    /// A cylinder around the zero point that stands upright, `half` of its height each way.
    pub fn cylinder(radius: Fx, half: Fx) -> Shape3 {
        let (radius, half) = (size(radius), size(half));
        Shape3::of(Vec3Fx::ZERO, Solid::Cylinder { radius, half })
    }

    /// A cone that stands on the zero point: a round base there, and its tip `height` above.
    pub fn cone(radius: Fx, height: Fx) -> Shape3 {
        let (radius, height) = (size(radius), size(height));
        Shape3::of(Vec3Fx::ZERO, Solid::Cone { radius, height })
    }

    /// A ring that lies flat around the zero point: `ring` from there to the middle of the tube, whose radius is
    /// `tube`.
    pub fn torus(ring: Fx, tube: Fx) -> Shape3 {
        let (ring, tube) = (size(ring), size(tube));
        Shape3::of(Vec3Fx::ZERO, Solid::Torus { ring, tube })
    }

    /// Flat ground at the height zero with hills on it, from a `seed`. The tops come near `high`, and `wide` is about how
    /// far it is from one hill to the next. Both count as at most 1,024 metres.
    pub fn hills(seed: u32, high: Fx, wide: Fx) -> Shape3 {
        let (high, wide) = (size(high), size(wide));
        Shape3::of(Vec3Fx::ZERO, Solid::Hills { seed, high, wide })
    }

    fn joined(mut self, other: Shape3, how: How, blend: Fx) -> Shape3 {
        let blend = size(blend);
        self.nodes.extend(other.nodes);
        self.nodes.push(Node::Join(Join { how, blend }));
        self
    }

    /// This shape and `other`. With a `blend` above zero the two melt together within that distance of the seam, which
    /// fills it by up to a quarter of `blend`. Each point is made of what the nearer one is made of.
    pub fn union(self, other: Shape3, blend: Fx) -> Shape3 {
        self.joined(other, How::Union, blend)
    }

    /// This shape without `other`. A `blend` rounds the rim off.
    pub fn subtract(self, other: Shape3, blend: Fx) -> Shape3 {
        self.joined(other, How::Subtract, blend)
    }

    /// Only what is in both, made of what this shape is made of. A `blend` rounds the rim off.
    pub fn intersect(self, other: Shape3, blend: Fx) -> Shape3 {
        self.joined(other, How::Intersect, blend)
    }

    /// The same shape, made of what `vein` is made of wherever `vein` is: ore in a hill, seen once it is dug free.
    pub fn inlay(self, vein: Shape3) -> Shape3 {
        self.joined(vein, How::Inlay, Fx::ZERO)
    }

    fn then(mut self, node: Node) -> Shape3 {
        self.nodes.push(node);
        self
    }

    /// The shape made larger by `by` on every side. Its outer corners become round.
    pub fn grown(self, by: Fx) -> Shape3 {
        self.then(Node::Grown { by: size(by) })
    }

    /// The shape made hollow, with a wall this thick. It is as large as before.
    pub fn shell(self, wall: Fx) -> Shape3 {
        self.then(Node::Shell { wall: size(wall) })
    }

    fn each_part(mut self, change: impl Fn(&mut Part)) -> Shape3 {
        for node in &mut self.nodes {
            if let Node::Part(part) = node {
                change(part);
            }
        }
        self
    }

    /// The shape moved by `by`.
    pub fn at(self, by: Vec3Fx) -> Shape3 {
        self.each_part(|part| part.at = part.at.add_sat(by))
    }

    /// The shape turned around the zero point.
    pub fn turned(self, by: QuatFx) -> Shape3 {
        self.each_part(|part| {
            part.at = by.rotate(part.at);
            match &mut part.solid {
                Solid::Ball { .. } => {}
                Solid::Capsule { along, .. } => *along = by.rotate(*along),
                _ => part.turn = by.mul(part.turn),
            }
        })
    }

    /// The shape made larger or smaller around the zero point, with its blends, growths and walls.
    pub fn scaled(self, by: Fx) -> Shape3 {
        let by = size(by);
        let mut out = self.each_part(|part| {
            part.at = part.at.scale_sat(by);
            part.solid = part.solid.scaled(by);
        });
        for node in &mut out.nodes {
            match node {
                Node::Part(_) => {}
                Node::Join(Join { blend: v, .. })
                | Node::Grown { by: v }
                | Node::Shell { wall: v } => *v = v.mul_sat(by),
            }
        }
        out
    }

    /// The whole shape so far made of `material`, a number that the look of a game gives a colour.
    pub fn made_of(self, material: u8) -> Shape3 {
        self.each_part(|part| part.material = material)
    }

    /// How many solids, joins and changes the shape has. A distance costs about this much.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// The distance at `p` and the material there. `open` is room to work in, kept between calls.
    pub(crate) fn sample(&self, p: Vec3Fx, open: &mut Vec<Sample>) -> Sample {
        open.clear();
        for node in &self.nodes {
            let sample = match node {
                Node::Part(part) => part.sample(p),
                Node::Join(join) => {
                    let (second, first) = (open.pop(), open.pop());
                    let none = (Fx(i32::MAX), 0); // never used: every join has its two shapes
                    join.apply(first.unwrap_or(none), second.unwrap_or(none))
                }
                Node::Grown { .. } | Node::Shell { .. } => match open.pop() {
                    Some(sample) => changed(node, sample),
                    None => continue, // cannot be: every change has its shape
                },
            };
            open.push(sample);
        }
        open.pop().unwrap_or((Fx(i32::MAX), 0))
    }

    /// What is left of the shape for points within `reach` of `p`: the same distance and material there, bit for bit,
    /// without the parts that cannot matter so near. Also the distance at `p`.
    pub(crate) fn near(&self, p: Vec3Fx, reach: i64) -> (Shape3, Fx) {
        // Each side of a join can change by `reach` on the way, and by its rounding.
        let sway = reach + 4 + self.nodes.len() as i64;
        let mut kept: Vec<Node> = Vec::new();
        let mut open: Vec<(Sample, usize)> = Vec::new(); // a shape's sample, and where its nodes begin
        for node in &self.nodes {
            let join = match node {
                Node::Part(part) => {
                    open.push((part.sample(p), kept.len()));
                    kept.push(*node);
                    continue;
                }
                Node::Join(join) => join,
                Node::Grown { .. } | Node::Shell { .. } => {
                    if let Some((sample, _)) = open.last_mut() {
                        *sample = changed(node, *sample);
                        kept.push(*node);
                    }
                    continue;
                }
            };
            let (Some((second, middle)), Some((first, start))) = (open.pop(), open.pop()) else {
                break; // cannot be: every join has its two shapes
            };
            let (a, b) = (i64::from(first.0.0), i64::from(second.0.0));
            let clear = 2 * sway + i64::from(join.blend.0);
            let (only_first, only_second) = match join.how {
                How::Union => (b - a > clear, a - b > clear),
                How::Subtract => (a + b > clear, false),
                How::Intersect => (a - b > clear, false),
                How::Inlay => (b > sway, false),
            };
            if only_first {
                kept.truncate(middle);
            } else if only_second {
                kept.drain(start..middle);
            } else {
                kept.push(*node);
            }
            open.push((join.apply(first, second), start));
        }
        let d = open.pop().map_or(Fx(i32::MAX), |(sample, _)| sample.0);
        (Shape3 { nodes: kept }, d)
    }

    /// A box that holds everything solid, not always the smallest. `None` if the shape has no end, as ground has not.
    pub fn bounds(&self) -> Option<Aabb3> {
        let end = |v: i64| Fx(v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32);
        let [min, max] = self
            .raw_bounds()?
            .map(|c| Vec3Fx::new(end(c[0]), end(c[1]), end(c[2])));
        Some(Aabb3 { min, max })
    }

    /// How far out from each part the shape can be solid. A blend or a growth takes in what lies a little off a shape.
    /// It is asked of each part and not of the box of the shape, since off the sharp rim where two parts meet a formula
    /// says less than the distance to the rim.
    fn reaches(&self) -> Vec<i64> {
        let (mut reaches, mut open) = (alloc::vec![0; self.nodes.len()], alloc::vec![0]);
        // From the end, each node comes before the shapes it takes.
        for (node, reach) in self.nodes.iter().zip(&mut reaches).rev() {
            let asked = open.pop().unwrap_or(0);
            *reach = asked;
            match node {
                Node::Part(_) => {}
                Node::Join(join) if join.how == How::Union => {
                    let blend = i64::from(join.blend.0);
                    let more = if blend > 0 { blend / 4 + 1 } else { 0 };
                    open.extend([asked + more; 2]);
                }
                Node::Join(_) => open.extend([asked; 2]),
                Node::Grown { by } => open.push(asked + i64::from(by.0)),
                Node::Shell { .. } => open.push(asked),
            }
        }
        reaches
    }

    pub(crate) fn raw_bounds(&self) -> Option<Bounds> {
        let mut open: Vec<Option<Bounds>> = Vec::new();
        for (node, reach) in self.nodes.iter().zip(self.reaches()) {
            let bounds = match node {
                Node::Part(part) => part
                    .bounds()
                    .map(|[low, high]| [low.map(|v| v - reach), high.map(|v| v + reach)]),
                Node::Join(join) => {
                    let (second, first) = (open.pop().flatten(), open.pop().flatten());
                    match (join.how, first, second) {
                        (How::Union, Some([al, ah]), Some([bl, bh])) => Some([
                            [0, 1, 2].map(|i| al[i].min(bl[i])),
                            [0, 1, 2].map(|i| ah[i].max(bh[i])),
                        ]),
                        (How::Union, ..) => None,
                        (How::Intersect, None, second) => second,
                        _ => first,
                    }
                }
                Node::Grown { .. } | Node::Shell { .. } => continue,
            };
            open.push(bounds);
        }
        open.pop().flatten()
    }

    /// The material, if the whole shape is made of one.
    pub(crate) fn one_material(&self) -> Option<u8> {
        let mut parts = self.nodes.iter().filter_map(|node| match node {
            Node::Part(part) => Some(part.material),
            _ => None,
        });
        let first = parts.next()?;
        parts.all(|m| m == first).then_some(first)
    }

    /// How far `p` is from the surface: below zero inside, zero on it. It is never more than the true distance, so a
    /// ball of this radius around `p` holds no surface. Rounding may add four of the smallest steps of an `Fx`, and
    /// one for each join.
    pub fn distance(&self, p: Vec3Fx) -> Fx {
        self.sample(p, &mut Vec::new()).0
    }

    /// What the shape is made of at `p`: the material of the nearest part, or of a vein there.
    pub fn material_at(&self, p: Vec3Fx) -> u8 {
        self.sample(p, &mut Vec::new()).1
    }
}
