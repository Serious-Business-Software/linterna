//! Fixed-point convex geometry: closest features and contacts.
//!
//! Every shape is a convex core polygon inflated by a radius, so circles, boxes, polygons and
//! capsules share one representation. All arithmetic widens to `i64` or `i128` before dividing or
//! multiplying, so coordinates anywhere in the configured scene never wrap.

use crate::GeomError;
use fixed::{Fx, Vec2Fx, isqrt_u64};

/// A contact between two placed convex shapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contact {
    /// Midpoint of the two deepest supporting points; it lies in the overlap region.
    pub point: Vec2Fx,
    /// Unit normal pointing from `second` toward `first`.
    pub normal: Vec2Fx,
    /// Penetration along the normal. Zero when the shapes only touch.
    pub depth: Fx,
}

/// A convex shape placed in the world's origin-relative frame.
///
/// The core is a convex polygon with at least one vertex, inflated by `radius`: one vertex for a
/// circle's centre, two for a capsule's segment, and the outline for a box or polygon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Convex {
    core: Vec<Vec2Fx>,
    radius: Fx,
}

impl Convex {
    fn new(core: Vec<Vec2Fx>, radius: Fx) -> Self {
        Self { core, radius }
    }

    /// A validated shape: one point, two distinct points, or a strictly convex counterclockwise
    /// polygon, inflated by a radius that is not negative.
    pub fn from_parts(core: Vec<Vec2Fx>, radius: Fx) -> Result<Self, GeomError> {
        if radius < Fx::ZERO {
            return Err(GeomError::OutOfRange);
        }
        match core.len() {
            0 => return Err(GeomError::TooFewPoints),
            1 => {}
            2 if core[0] == core[1] => return Err(GeomError::Degenerate),
            2 => {}
            n => {
                let first = core[0];
                for i in 0..n {
                    let (a, b, c) = (core[i], core[(i + 1) % n], core[(i + 2) % n]);
                    if turn(a, b, c) <= 0 {
                        return Err(GeomError::NotConvex);
                    }
                    // Every vertex after the first turns further around it, so the outline winds once.
                    if i + 2 < n && turn(first, b, c) <= 0 {
                        return Err(GeomError::NotConvex);
                    }
                }
            }
        }
        Ok(Self::new(core, radius))
    }

    /// A shape built without validation, for trusted placement code (physics `place_shape`) whose
    /// cores are convex by construction.
    pub fn from_parts_unchecked(core: Vec<Vec2Fx>, radius: Fx) -> Self {
        Self::new(core, radius)
    }

    /// A circle of `radius` centred on the origin, as a query probe.
    pub fn circle(radius: Fx) -> Self {
        Self::new(vec![Vec2Fx::ZERO], radius)
    }

    /// An axis-aligned box of half extents `half` centred on the origin, corners counterclockwise
    /// from the minimum corner.
    pub fn aabb(half: Vec2Fx) -> Self {
        let (x, y) = (half.x, half.y);
        Self::new(
            vec![
                Vec2Fx::new(x.neg(), y.neg()),
                Vec2Fx::new(x, y.neg()),
                Vec2Fx::new(x, y),
                Vec2Fx::new(x.neg(), y),
            ],
            Fx::ZERO,
        )
    }

    /// The core polygon, in counterclockwise order.
    pub fn core(&self) -> &[Vec2Fx] {
        &self.core
    }

    /// The inflation radius around the core.
    pub fn radius(&self) -> Fx {
        self.radius
    }

    /// Average of the core vertices, which always lies inside the core.
    pub fn center(&self) -> Vec2Fx {
        let count = self.core.len() as i128;
        let sum = self.core.iter().fold((0i128, 0i128), |sum, v| {
            (sum.0 + i128::from(v.x.0), sum.1 + i128::from(v.y.0))
        });
        Vec2Fx::new(Fx((sum.0 / count) as i32), Fx((sum.1 / count) as i32))
    }

    /// Conservative axis-aligned bounds: the core's extent expanded by the radius.
    pub fn bounds(&self) -> (Vec2Fx, Vec2Fx) {
        let mut min = self.core[0];
        let mut max = self.core[0];
        for &vertex in &self.core {
            min = Vec2Fx::new(min.x.min(vertex.x), min.y.min(vertex.y));
            max = Vec2Fx::new(max.x.max(vertex.x), max.y.max(vertex.y));
        }
        let radius = self.radius;
        (
            Vec2Fx::new(min.x.sub(radius), min.y.sub(radius)),
            Vec2Fx::new(max.x.add(radius), max.y.add(radius)),
        )
    }

    /// The same shape moved by `delta`.
    pub fn translate(&self, delta: Vec2Fx) -> Self {
        Self {
            core: self.core.iter().map(|&v| v.add(delta)).collect(),
            radius: self.radius,
        }
    }

    /// The same core with the inflation radius grown by `amount`, used for skin sweeps.
    pub fn inflate(&self, amount: Fx) -> Self {
        Self {
            core: self.core.clone(),
            radius: self.radius.add(amount),
        }
    }
}

/// Generates one contact for two placed shapes.
///
/// Returns `None` when the shapes are apart, and a contact with depth zero when they only touch.
pub fn contact(first: &Convex, second: &Convex) -> Option<Contact> {
    if first.core.len() == 1 {
        point_contact(first, second, false)
    } else if second.core.len() == 1 {
        point_contact(second, first, true)
    } else {
        polygon_contact(first, second)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContactPoint {
    pub point: Vec2Fx,
    pub depth: Fx,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContactManifold {
    pub normal: Vec2Fx,
    pub points: Vec<ContactPoint>,
}

/// Generates up to two contact points for two polygons, clipping the incident face against the
/// reference face. Rounded shapes and non-overlapping cores keep the single closest-feature point.
pub fn contact_manifold(first: &Convex, second: &Convex) -> Option<ContactManifold> {
    if first.core.len() < 3
        || second.core.len() < 3
        || first.radius != Fx::ZERO
        || second.radius != Fx::ZERO
    {
        return contact(first, second).map(|hit| ContactManifold {
            normal: hit.normal,
            points: vec![ContactPoint {
                point: hit.point,
                depth: hit.depth,
            }],
        });
    }
    if let Some(manifold) = rectangle_manifold(first, second) {
        return Some(manifold);
    }
    if cores_meet(&first.core, &second.core)
        && let Some(manifold) = sat_manifold(first, second)
    {
        return Some(manifold);
    }
    contact(first, second).map(|hit| ContactManifold {
        normal: hit.normal,
        points: vec![ContactPoint {
            point: hit.point,
            depth: hit.depth,
        }],
    })
}

// Only canonical unrounded boxes, with edges representable by the same
// signed differences as axes(). The caller has checked both radii.
fn rectangle_manifold(a: &Convex, b: &Convex) -> Option<ContactManifold> {
    let corners = |core: &[Vec2Fx]| {
        let &[lo, right, hi, left] = core else {
            return None;
        };
        (lo.x < hi.x
            && lo.y < hi.y
            && hi.x.raw().checked_sub(lo.x.raw()).is_some()
            && hi.y.raw().checked_sub(lo.y.raw()).is_some()
            && right == Vec2Fx::new(hi.x, lo.y)
            && left == Vec2Fx::new(lo.x, hi.y))
        .then_some((lo, hi))
    };
    let (a0, a1) = corners(&a.core)?;
    let (b0, b1) = corners(&b.core)?;
    let gap = |high: Fx, low: Fx| i64::from(high.raw()) - i64::from(low.raw());
    // SAT sees the negative Y axis first and positive X second, retaining
    // the first minimum and preferring forward on an exact tie.
    let (depth, index, normal) = [
        (gap(b1.y, a0.y), 0, Vec2Fx::new(Fx::ZERO, Fx::ONE)),
        (gap(a1.y, b0.y), 2, Vec2Fx::new(Fx::ZERO, -Fx::ONE)),
        (gap(a1.x, b0.x), 1, Vec2Fx::new(-Fx::ONE, Fx::ZERO)),
        (gap(b1.x, a0.x), 3, Vec2Fx::new(Fx::ONE, Fx::ZERO)),
    ]
    .into_iter()
    .min_by_key(|entry| entry.0)?;
    if depth < 0 {
        return None;
    }
    clipped_manifold(
        normal,
        -normal,
        face(&a.core, index),
        face(&b.core, (index + 2) % 4),
    )
}

fn sat_manifold(first: &Convex, second: &Convex) -> Option<ContactManifold> {
    let mut best: Option<(i128, Vec2Fx, bool, bool)> = None;
    for (from_first, axis) in axes(&first.core)
        .into_iter()
        .map(|axis| (true, axis))
        .chain(axes(&second.core).into_iter().map(|axis| (false, axis)))
    {
        let (a_min, a_max) = project(&first.core, axis);
        let (b_min, b_max) = project(&second.core, axis);
        let forward = a_max - b_min;
        let backward = b_max - a_min;
        let overlap = forward.min(backward);
        if overlap < 0 {
            return None;
        }
        if best.is_none_or(|(known, _, _, _)| overlap < known) {
            best = Some((overlap, axis, backward < forward, from_first));
        }
    }
    let (_, axis, positive, from_first) = best?;
    let normal = if positive {
        axis
    } else {
        Vec2Fx::new(axis.x.neg(), axis.y.neg())
    };
    let reference_out = if from_first {
        Vec2Fx::new(normal.x.neg(), normal.y.neg())
    } else {
        normal
    };
    let (reference, incident) = if from_first {
        (&first.core, &second.core)
    } else {
        (&second.core, &first.core)
    };
    let reference_index = face_index(reference, reference_out);
    let incident_index = face_index(
        incident,
        Vec2Fx::new(reference_out.x.neg(), reference_out.y.neg()),
    );
    clipped_manifold(
        normal,
        reference_out,
        face(reference, reference_index),
        face(incident, incident_index),
    )
}

fn clipped_manifold(
    normal: Vec2Fx,
    reference_out: Vec2Fx,
    (reference_a, reference_b): (Vec2Fx, Vec2Fx),
    (incident_a, incident_b): (Vec2Fx, Vec2Fx),
) -> Option<ContactManifold> {
    let clipped = clip_face(incident_a, incident_b, reference_a, reference_b)?;
    let mut points = Vec::new();
    for point in clipped {
        let separation = dot_raw(point.sub(reference_a), reference_out);
        let value = ((separation + 32_768) >> 16) as i32;
        if value > 1 {
            continue;
        }
        let shift = Fx(value >> 1);
        let midpoint = point.sub(reference_out.scale(shift));
        let depth = Fx((-value).max(0));
        if points
            .last()
            .is_none_or(|last: &ContactPoint| last.point != midpoint)
        {
            points.push(ContactPoint {
                point: midpoint,
                depth,
            });
        }
    }
    if points.is_empty() {
        return None;
    }
    Some(ContactManifold { normal, points })
}

/// Up to two contact points between a mover and a segment along `segment_contact`'s normal: a
/// polygon with no radius whose normal is the face normal (within two raw units) clips its incident
/// face to the segment as polygons do; anything else gets the single contact point.
pub fn segment_manifold(mover: &Convex, segment: &crate::Segment) -> Option<ContactManifold> {
    let hit = crate::segment_contact(mover, segment)?;
    let single = ContactManifold {
        normal: hit.normal,
        points: vec![ContactPoint {
            point: hit.point,
            depth: hit.depth,
        }],
    };
    let edge = segment.b.sub(segment.a);
    let span = i128::from(edge.length_raw());
    if mover.core.len() < 3
        || mover.radius != Fx::ZERO
        || span == 0
        || dot_raw(hit.normal, edge).abs() > 2 * span
    {
        return Some(single);
    }
    let into = Vec2Fx::new(hit.normal.x.neg(), hit.normal.y.neg());
    let (incident_a, incident_b) = face(&mover.core, face_index(&mover.core, into));
    let Some(clipped) = clip_face(incident_a, incident_b, segment.a, segment.b) else {
        return Some(single);
    };
    let mut points: Vec<ContactPoint> = Vec::new();
    for point in clipped {
        let value = ((dot_raw(point.sub(segment.a), hit.normal) + 32_768) >> 16) as i32;
        if value > 1 {
            continue;
        }
        let midpoint = point.sub(hit.normal.scale(Fx(value >> 1)));
        if points.last().is_none_or(|last| last.point != midpoint) {
            points.push(ContactPoint {
                point: midpoint,
                depth: Fx((-value).max(0)),
            });
        }
    }
    if points.is_empty() {
        return Some(single);
    }
    Some(ContactManifold {
        normal: hit.normal,
        points,
    })
}

fn face_index(core: &[Vec2Fx], direction: Vec2Fx) -> usize {
    let mut best = (i128::MIN, 0);
    for (index, axis) in axes(core).into_iter().enumerate() {
        let value = dot_raw(axis, direction);
        if value > best.0 {
            best = (value, index);
        }
    }
    best.1
}

fn face(core: &[Vec2Fx], index: usize) -> (Vec2Fx, Vec2Fx) {
    (core[index], core[(index + 1) % core.len()])
}

fn clip_face(
    incident_a: Vec2Fx,
    incident_b: Vec2Fx,
    reference_a: Vec2Fx,
    reference_b: Vec2Fx,
) -> Option<[Vec2Fx; 2]> {
    let edge = reference_b.sub(reference_a);
    let extent = dot_raw(edge, edge);
    if extent == 0 {
        return None;
    }
    let (mut low, mut high, mut low_value, mut high_value) =
        if dot_raw(incident_a.sub(reference_a), edge) <= dot_raw(incident_b.sub(reference_a), edge)
        {
            (
                incident_a,
                incident_b,
                dot_raw(incident_a.sub(reference_a), edge),
                dot_raw(incident_b.sub(reference_a), edge),
            )
        } else {
            (
                incident_b,
                incident_a,
                dot_raw(incident_b.sub(reference_a), edge),
                dot_raw(incident_a.sub(reference_a), edge),
            )
        };
    if high_value < 0 || low_value > extent {
        return None;
    }
    if low_value < 0 {
        low = interpolate(low, high, low_value, high_value, 0);
        low_value = 0;
    }
    if high_value > extent {
        high = interpolate(low, high, low_value, high_value, extent);
        high_value = extent;
    }
    let _ = (low_value, high_value);
    Some([low, high])
}

fn interpolate(a: Vec2Fx, b: Vec2Fx, from: i128, to: i128, target: i128) -> Vec2Fx {
    let span = to - from;
    if span == 0 {
        return a;
    }
    let ratio = Fx((((target - from) << 16) / span) as i32);
    a.add(b.sub(a).scale(ratio))
}

fn polygon_contact(first: &Convex, second: &Convex) -> Option<Contact> {
    let reach = radii(first, second);
    if cores_meet(&first.core, &second.core) {
        return sat_contact(first, second, reach);
    }
    let (deep, closest, distance) = closest_features(&first.core, &second.core);
    if distance > (reach as u128) * (reach as u128) {
        return None;
    }
    let gap = length(distance) as i64;
    let normal = unit(deep.sub(closest));
    Some(Contact {
        point: midpoint(
            deep.sub(normal.scale(first.radius)),
            closest.add(normal.scale(second.radius)),
        ),
        normal,
        depth: Fx((reach - gap) as i32),
    })
}

/// Separating-axis contact for cores that overlap or touch. The chosen axis has the smallest
/// overlap, and ties go to the earlier axis in feature order.
fn sat_contact(first: &Convex, second: &Convex, reach: i64) -> Option<Contact> {
    let mut best: Option<(i128, Vec2Fx, bool)> = None;
    for axis in axes(&first.core).into_iter().chain(axes(&second.core)) {
        let (a_min, a_max) = project(&first.core, axis);
        let (b_min, b_max) = project(&second.core, axis);
        // Push the first core out through the nearer side of the second, which is also the
        // penetration depth when one core contains the other.
        let forward = a_max - b_min;
        let backward = b_max - a_min;
        let overlap = forward.min(backward);
        if overlap < 0 {
            return None;
        }
        if best.is_none_or(|(depth, _, _)| overlap < depth) {
            best = Some((overlap, axis, backward < forward));
        }
    }
    let Some((overlap, axis, positive)) = best else {
        return Some(coincident(first, second));
    };
    let normal = if positive {
        axis
    } else {
        Vec2Fx::new(axis.x.neg(), axis.y.neg())
    };
    Some(Contact {
        point: midpoint(
            extreme(&first.core, Vec2Fx::new(normal.x.neg(), normal.y.neg())),
            extreme(&second.core, normal),
        ),
        normal,
        depth: Fx((((overlap + i128::from(reach) * i128::from(Fx::ONE.0)) >> 16) as i32).max(0)),
    })
}

/// A single-vertex core against any other core. `flipped` turns the result around so the caller
/// always receives a normal pointing from its second argument toward its first.
fn point_contact(point: &Convex, other: &Convex, flipped: bool) -> Option<Contact> {
    let reach = radii(point, other);
    let center = point.core[0];
    let hit = if other.core.len() >= 3 && contains(other.core(), center) {
        let (normal, distance, surface) = nearest_face(center, other.core());
        Contact {
            point: midpoint(center, surface),
            normal,
            depth: Fx((i64::from(distance.0) + reach) as i32),
        }
    } else {
        let (deep, closest, distance) = closest_features(&point.core, other.core());
        if distance == 0 {
            return Some(orient(coincident(point, other), flipped));
        }
        if distance > (reach as u128) * (reach as u128) {
            return None;
        }
        let gap = length(distance) as i64;
        let normal = unit(deep.sub(closest));
        Contact {
            point: midpoint(
                deep.sub(normal.scale(point.radius)),
                closest.add(normal.scale(other.radius)),
            ),
            normal,
            depth: Fx((reach - gap) as i32),
        }
    };
    Some(orient(hit, flipped))
}

fn coincident(first: &Convex, second: &Convex) -> Contact {
    Contact {
        point: first.center(),
        normal: Vec2Fx::new(Fx::ONE, Fx::ZERO),
        depth: Fx(radii(first, second) as i32),
    }
}

fn orient(contact: Contact, flipped: bool) -> Contact {
    if flipped {
        Contact {
            normal: Vec2Fx::new(contact.normal.x.neg(), contact.normal.y.neg()),
            ..contact
        }
    } else {
        contact
    }
}

pub fn radii(first: &Convex, second: &Convex) -> i64 {
    i64::from(first.radius.0) + i64::from(second.radius.0)
}

pub fn length(distance_sq: u128) -> u32 {
    isqrt_u64(distance_sq.min(u128::from(u64::MAX)) as u64)
}

fn contains(polygon: &[Vec2Fx], point: Vec2Fx) -> bool {
    (0..polygon.len()).all(|i| {
        let a = polygon[i];
        cross_raw(polygon[(i + 1) % polygon.len()].sub(a), point.sub(a)) >= 0
    })
}

/// The outward normal of the nearest face, its distance, and its closest point, for a point inside.
fn nearest_face(point: Vec2Fx, polygon: &[Vec2Fx]) -> (Vec2Fx, Fx, Vec2Fx) {
    let mut best: Option<(i128, Vec2Fx, Fx, Vec2Fx)> = None;
    for i in 0..polygon.len() {
        let a = polygon[i];
        let b = polygon[(i + 1) % polygon.len()];
        let edge = b.sub(a);
        let divisor = i128::from(edge.length_raw().max(1));
        let distance = cross_raw(edge, point.sub(a)) / divisor;
        if best.is_none_or(|(known, _, _, _)| distance < known) {
            let normal = unit(Vec2Fx::new(edge.y, edge.x.neg()));
            let surface = closest_on_segment(point, a, b);
            best = Some((distance, normal, Fx(distance as i32), surface));
        }
    }
    best.map(|(_, normal, distance, surface)| (normal, distance, surface))
        .unwrap_or((Vec2Fx::new(Fx::ONE, Fx::ZERO), Fx::ZERO, point))
}

/// The closest pair of points between two cores, as `(on_first, on_second, squared distance)`.
pub fn closest_features(first: &[Vec2Fx], second: &[Vec2Fx]) -> (Vec2Fx, Vec2Fx, u128) {
    let mut best = (first[0], second[0], u128::MAX);
    for &a in first {
        for &b in second {
            consider(&mut best, a, b);
        }
    }
    if first.len() >= 2 {
        for &b in second {
            for i in 0..first.len() {
                let a = closest_on_segment(b, first[i], first[(i + 1) % first.len()]);
                consider(&mut best, a, b);
            }
        }
    }
    if second.len() >= 2 {
        for &a in first {
            for i in 0..second.len() {
                let b = closest_on_segment(a, second[i], second[(i + 1) % second.len()]);
                consider(&mut best, a, b);
            }
        }
    }
    best
}

fn consider(best: &mut (Vec2Fx, Vec2Fx, u128), a: Vec2Fx, b: Vec2Fx) {
    let distance = distance_sq(a, b);
    if distance < best.2 {
        *best = (a, b, distance);
    }
}

fn closest_on_segment(point: Vec2Fx, a: Vec2Fx, b: Vec2Fx) -> Vec2Fx {
    let edge = b.sub(a);
    let extent = i128::from(edge.length_sq_raw());
    if extent == 0 {
        return a;
    }
    let projection = dot_raw(point.sub(a), edge);
    if projection <= 0 {
        return a;
    }
    if projection >= extent {
        return b;
    }
    a.add(edge.scale(Fx(((projection << 16) / extent) as i32)))
}

fn midpoint(a: Vec2Fx, b: Vec2Fx) -> Vec2Fx {
    let mean = |p: Fx, q: Fx| Fx(((i64::from(p.0) + i64::from(q.0)) / 2) as i32);
    Vec2Fx::new(mean(a.x, b.x), mean(a.y, b.y))
}

pub fn unit(vector: Vec2Fx) -> Vec2Fx {
    vector.normalize_or_zero()
}

pub fn dot_raw(a: Vec2Fx, b: Vec2Fx) -> i128 {
    i128::from(a.x.0) * i128::from(b.x.0) + i128::from(a.y.0) * i128::from(b.y.0)
}

/// The cross product of `a - o` and `b - o`, exact in `i128` for any coordinates.
fn turn(o: Vec2Fx, a: Vec2Fx, b: Vec2Fx) -> i128 {
    let d = |p: Vec2Fx| {
        (
            i128::from(p.x.0) - i128::from(o.x.0),
            i128::from(p.y.0) - i128::from(o.y.0),
        )
    };
    let ((ax, ay), (bx, by)) = (d(a), d(b));
    ax * by - ay * bx
}

fn cross_raw(a: Vec2Fx, b: Vec2Fx) -> i128 {
    i128::from(a.x.0) * i128::from(b.y.0) - i128::from(a.y.0) * i128::from(b.x.0)
}

fn distance_sq(a: Vec2Fx, b: Vec2Fx) -> u128 {
    let dx = i128::from(a.x.0) - i128::from(b.x.0);
    let dy = i128::from(a.y.0) - i128::from(b.y.0);
    (dx * dx + dy * dy) as u128
}

fn axes(core: &[Vec2Fx]) -> Vec<Vec2Fx> {
    let mut out = Vec::new();
    if core.len() < 2 {
        return out;
    }
    let count = if core.len() == 2 { 1 } else { core.len() };
    for i in 0..count {
        let edge = core[(i + 1) % core.len()].sub(core[i]);
        let normal = unit(Vec2Fx::new(edge.y, edge.x.neg()));
        if normal != Vec2Fx::ZERO {
            out.push(normal);
        }
    }
    out
}

fn project(core: &[Vec2Fx], axis: Vec2Fx) -> (i128, i128) {
    let mut min = i128::MAX;
    let mut max = i128::MIN;
    for &vertex in core {
        let value = dot_raw(vertex, axis);
        min = min.min(value);
        max = max.max(value);
    }
    (min, max)
}

pub fn cores_meet(first: &[Vec2Fx], second: &[Vec2Fx]) -> bool {
    if (first.len() >= 3 && second.iter().any(|&p| contains(first, p)))
        || (second.len() >= 3 && first.iter().any(|&p| contains(second, p)))
    {
        return true;
    }
    if first.len() < 2 || second.len() < 2 {
        return false;
    }
    (0..first.len()).any(|i| {
        let edge = (first[i], first[(i + 1) % first.len()]);
        (0..second.len())
            .any(|j| segments_meet(edge.0, edge.1, second[j], second[(j + 1) % second.len()]))
    })
}

fn segments_meet(p1: Vec2Fx, p2: Vec2Fx, p3: Vec2Fx, p4: Vec2Fx) -> bool {
    let d1 = cross_raw(p4.sub(p3), p1.sub(p3));
    let d2 = cross_raw(p4.sub(p3), p2.sub(p3));
    let d3 = cross_raw(p2.sub(p1), p3.sub(p1));
    let d4 = cross_raw(p2.sub(p1), p4.sub(p1));
    if ((d1 > 0 && d2 < 0) || (d1 < 0 && d2 > 0)) && ((d3 > 0 && d4 < 0) || (d3 < 0 && d4 > 0)) {
        return true;
    }
    (d1 == 0 && within(p3, p4, p1))
        || (d2 == 0 && within(p3, p4, p2))
        || (d3 == 0 && within(p1, p2, p3))
        || (d4 == 0 && within(p1, p2, p4))
}

fn within(a: Vec2Fx, b: Vec2Fx, point: Vec2Fx) -> bool {
    point.x.0 >= a.x.0.min(b.x.0)
        && point.x.0 <= a.x.0.max(b.x.0)
        && point.y.0 >= a.y.0.min(b.y.0)
        && point.y.0 <= a.y.0.max(b.y.0)
}

/// Average of the core vertices that are furthest along `direction`.
fn extreme(core: &[Vec2Fx], direction: Vec2Fx) -> Vec2Fx {
    let mut best = i128::MIN;
    let mut sum = (0i128, 0i128);
    let mut count = 0i128;
    for &vertex in core {
        let value = dot_raw(vertex, direction);
        if value > best {
            best = value;
            sum = (i128::from(vertex.x.0), i128::from(vertex.y.0));
            count = 1;
        } else if value == best {
            sum.0 += i128::from(vertex.x.0);
            sum.1 += i128::from(vertex.y.0);
            count += 1;
        }
    }
    Vec2Fx::new(Fx((sum.0 / count) as i32), Fx((sum.1 / count) as i32))
}

#[test]
fn rectangle_faces_match_general_sat() {
    for (x, y) in [(1, 1), (7, 23), (65536, 65536), (8388608, 65536)] {
        let a = Convex::aabb(Vec2Fx::new(Fx(x), Fx(y)));
        let b = Convex::aabb(Vec2Fx::new(Fx(65536), Fx(65536)));
        for i in [-1, 0, 1] {
            for j in [-1, 0, 1] {
                for edge in [-1, 0, 1] {
                    let other = b.translate(Vec2Fx::new(
                        Fx(i * (x + 65536 + edge)),
                        Fx(j * (y + 65536 + edge)),
                    ));
                    for (u, v) in [(&a, &other), (&other, &a)] {
                        assert_eq!(rectangle_manifold(u, v), sat_manifold(u, v));
                    }
                }
            }
        }
    }
}
