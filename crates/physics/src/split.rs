//! Splitting convex colliders (shapes and maps contract, fixed rule 8).

use geom::{GeomError, mul_round_div, round_div};

use crate::config::POLYGON_VERTEX_CEILING;
use crate::{
    Angle, BodyDef, BodyId, BodyKind, ColliderDef, ColliderId, ColliderShape, ConvexShape, Fx,
    LocalPose, PhysicsCommand, PhysicsError, PhysicsWorld, Pose, Vec2Fx, Velocity, rotate, sin_cos,
};

/// A cutting line in the collider's local frame: through `point`, along `direction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplitLine {
    pub point: Vec2Fx,
    pub direction: Vec2Fx,
}

/// A convex collider's core polygon in its local frame, counterclockwise; circles and capsules
/// have none.
pub(crate) fn core(shape: &ConvexShape) -> Result<Vec<Vec2Fx>, PhysicsError> {
    match shape {
        ConvexShape::Box { half_extents } | ConvexShape::Aabb { half_extents } => {
            let (x, y) = (half_extents.x, half_extents.y);
            Ok(vec![
                Vec2Fx::new(x.neg(), y.neg()),
                Vec2Fx::new(x, y.neg()),
                Vec2Fx::new(x, y),
                Vec2Fx::new(x.neg(), y),
            ])
        }
        ConvexShape::Polygon { vertices } => Ok(vertices.clone()),
        ConvexShape::Circle { .. } | ConvexShape::Capsule { .. } => Err(
            PhysicsError::InvalidValue("split needs a box, AABB or polygon"),
        ),
    }
}

pub(crate) fn geom_error(error: GeomError) -> PhysicsError {
    match error {
        GeomError::OutOfRange => PhysicsError::LimitExceeded("split out of range"),
        _ => PhysicsError::InvalidValue("split shape"),
    }
}

/// Whether a repaired piece is usable: at least `min_area_raw` (raw units squared) and at most
/// `max_vertices` vertices.
pub(crate) fn piece_fits(piece: &[Vec2Fx], min_area_raw: i64, max_vertices: u32) -> bool {
    let limit = max_vertices as usize;
    let area2 = geom::ring_area2(piece);
    piece.len() <= limit && area2 >= 2 * i128::from(min_area_raw)
}

/// Splits a box, AABB or polygon along `line` into `[left, right]` of its direction, each a
/// polygon in the parent collider's frame, strictly convex and starting at its canonical first
/// vertex. `None` when the line misses, a piece keeps fewer than three vertices, a piece's area
/// is below `min_area_raw`, or a piece needs more vertices than any configuration's `max_polygon_vertices` accepts
/// (64); `fracture` checks the world's own limit.
pub fn split_convex(
    shape: &ConvexShape,
    line: SplitLine,
    min_area_raw: i64,
) -> Result<Option<[ConvexShape; 2]>, PhysicsError> {
    let core = core(shape)?;
    let [left, right] =
        geom::split_convex_polygon(&core, line.point, line.direction).map_err(geom_error)?;
    let (Some(left), Some(right)) = (left, right) else {
        return Ok(None);
    };
    let fits = |piece: &[Vec2Fx]| piece_fits(piece, min_area_raw, POLYGON_VERTEX_CEILING);
    if !fits(&left) || !fits(&right) {
        return Ok(None);
    }
    Ok(Some([
        ConvexShape::Polygon { vertices: left },
        ConvexShape::Polygon { vertices: right },
    ]))
}

/// `2 pi` in Q16.16: the lever term of a turning body's point velocity, since
/// `Velocity::angular` is in turns per second.
pub(crate) const TAU: i128 = 411_775;
const ONE: i128 = 1 << 16;

/// A convex collider's area, mass, centroid and inertia.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MassProperties {
    /// The area in raw units squared.
    pub area_raw: i64,
    pub mass: Fx,
    /// In the body frame.
    pub centroid: Vec2Fx,
    /// About the centroid.
    pub inertia: Fx,
}

fn limit(error: GeomError) -> PhysicsError {
    match error {
        GeomError::OutOfRange => PhysicsError::LimitExceeded("mass properties"),
        other => geom_error(other),
    }
}

fn fx(value: i128) -> Result<Fx, PhysicsError> {
    i32::try_from(value)
        .map(Fx)
        .map_err(|_| PhysicsError::LimitExceeded("mass properties"))
}

/// Twice the signed area and the centroid numerators `(Sx, Sy)` over `3 * area2`.
fn first_moments(ring: &[Vec2Fx]) -> Result<(i128, i128, i128), PhysicsError> {
    let n = ring.len();
    let wide = |v: Vec2Fx| [i128::from(v.x.raw()), i128::from(v.y.raw())];
    let (mut area2, mut sx, mut sy) = (0i128, 0i128, 0i128);
    for i in 0..n {
        let ([ax, ay], [bx, by]) = (wide(ring[i]), wide(ring[(i + 1) % n]));
        let cross = ax * by - ay * bx;
        area2 += cross;
        sx = (ax + bx)
            .checked_mul(cross)
            .and_then(|t| sx.checked_add(t))
            .ok_or(limit(GeomError::OutOfRange))?;
        sy = (ay + by)
            .checked_mul(cross)
            .and_then(|t| sy.checked_add(t))
            .ok_or(limit(GeomError::OutOfRange))?;
    }
    Ok((area2, sx, sy))
}

/// `(area2, N)` with the second moment about the centroid over the area equal to
/// `N / (18 area2^2)` raw units squared. The ring is first moved (exactly) so its rounded
/// centroid is the origin, which keeps the sums small and changes nothing.
fn second_moment(ring: &[Vec2Fx]) -> Result<(i128, i128), PhysicsError> {
    let (area2, sx, sy) = first_moments(ring)?;
    let c = Vec2Fx::new(
        fx(round_div(sx, 3 * area2).map_err(limit)?)?,
        fx(round_div(sy, 3 * area2).map_err(limit)?)?,
    );
    let moved: Vec<Vec2Fx> = ring.iter().map(|&p| p.sub(c)).collect();
    let (_, sx, sy) = first_moments(&moved)?;
    let n = moved.len();
    let wide = |v: Vec2Fx| [i128::from(v.x.raw()), i128::from(v.y.raw())];
    let mut sigma = 0i128;
    for i in 0..n {
        let ([ax, ay], [bx, by]) = (wide(moved[i]), wide(moved[(i + 1) % n]));
        let cross = ax * by - ay * bx;
        let squares = ax * ax + ax * bx + bx * bx + ay * ay + ay * by + by * by;
        sigma = cross
            .checked_mul(squares)
            .and_then(|t| sigma.checked_add(t))
            .ok_or(limit(GeomError::OutOfRange))?;
    }
    let n = (3 * area2)
        .checked_mul(sigma)
        .and_then(|t| t.checked_sub(2 * (sx * sx + sy * sy)))
        .ok_or(limit(GeomError::OutOfRange))?;
    Ok((area2, n))
}

/// The core in the body frame: each vertex turned by the local rotation (an AABB does not turn)
/// with one rule 1 rounding per coordinate, then offset.
fn body_frame(shape: &ConvexShape, local: LocalPose) -> Result<Vec<Vec2Fx>, PhysicsError> {
    let turn = match shape {
        ConvexShape::Aabb { .. } => Angle(0),
        _ => local.rotation,
    };
    let (sin, cos) = sin_cos(turn);
    let (s, c) = (i128::from(sin.raw()), i128::from(cos.raw()));
    core(shape)?
        .into_iter()
        .map(|v| {
            let (x, y) = (i128::from(v.x.raw()), i128::from(v.y.raw()));
            let rx = fx(round_div(c * x - s * y, ONE).map_err(limit)?)?;
            let ry = fx(round_div(s * x + c * y, ONE).map_err(limit)?)?;
            Ok(local.offset.add(Vec2Fx::new(rx, ry)))
        })
        .collect()
}

/// Area, mass at `density`, body-frame centroid and inertia about the centroid of a box, AABB or
/// polygon collider (circles and capsules are `InvalidValue`), each rounded once by rule 1 from
/// checked exact sums; a mass or inertia past `Fx` is `LimitExceeded`.
pub fn mass_properties(
    shape: &ConvexShape,
    local: LocalPose,
    density: Fx,
) -> Result<MassProperties, PhysicsError> {
    let ring = core(shape)?;
    let (area2, sx, sy) = first_moments(&ring)?;
    let (_, n) = second_moment(&ring)?;
    if area2 <= 0 {
        return Err(PhysicsError::InvalidValue(
            "mass properties of an empty shape",
        ));
    }
    let turn = match shape {
        ConvexShape::Aabb { .. } => Angle(0),
        _ => local.rotation,
    };
    let (sin, cos) = sin_cos(turn);
    let (s, c) = (i128::from(sin.raw()), i128::from(cos.raw()));
    let centre = |a: i128| round_div(a, 3 * area2 * ONE).map_err(limit).and_then(fx);
    let centroid = local.offset.add(Vec2Fx::new(
        centre(c * sx - s * sy)?,
        centre(s * sx + c * sy)?,
    ));
    let density = i128::from(density.raw());
    let area_raw = i64::try_from(round_div(area2, 2).map_err(limit)?)
        .map_err(|_| limit(GeomError::OutOfRange))?;
    Ok(MassProperties {
        area_raw,
        mass: fx(round_div(density * area2, 2 * ONE * ONE).map_err(limit)?)?,
        centroid,
        inertia: fx(mul_round_div(density, n, 36 * area2 * ONE * ONE * ONE * ONE).map_err(limit)?)?,
    })
}

/// The new IDs of a fracture's two pieces, `[left, right]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FractureIds {
    pub bodies: [BodyId; 2],
    pub colliders: [ColliderId; 2],
}

/// The commands that break a dynamic body's only collider along `line` (fixed rule 8): remove the
/// body, then insert each piece as a body at its own rounded centroid with the parent's angle,
/// angular velocity and point velocity, and a polygon collider with the identity pose and the
/// parent's filter, material and kind. `Ok(None)` changes nothing: the line misses, or a piece is
/// too small, has too many vertices for this world, or reaches past `max_shape_extent` from its
/// centroid.
///
/// The two pieces touch along the cut, so they contact each other on the next tick unless the
/// game's collision filter keeps them apart. A piece much larger than about 68 by 68 units is
/// `LimitExceeded`, because its exact inertia denominator no longer fits `i128`.
pub fn fracture(
    world: &PhysicsWorld,
    collider: ColliderId,
    line: SplitLine,
    min_area_raw: i64,
    ids: FractureIds,
) -> Result<Option<Vec<PhysicsCommand>>, PhysicsError> {
    let topology = world
        .topology()
        .ok_or(PhysicsError::InvalidValue("fracture needs topology"))?;
    let def = topology
        .colliders
        .get(&collider)
        .ok_or(PhysicsError::MissingCollider(collider))?;
    let ColliderShape::Convex(shape) = &def.shape else {
        return Err(PhysicsError::InvalidValue(
            "fracture needs a convex collider",
        ));
    };
    if matches!(shape, ConvexShape::Aabb { .. }) {
        return Err(PhysicsError::InvalidValue(
            "an AABB does not turn with its body",
        ));
    }
    let parent = topology
        .bodies
        .get(&def.body)
        .ok_or(PhysicsError::MissingBody(def.body))?;
    let BodyKind::Dynamic {
        mass,
        ccd,
        can_sleep,
        ..
    } = parent.kind
    else {
        return Err(PhysicsError::InvalidValue("fracture needs a dynamic body"));
    };
    let alone = topology
        .colliders
        .values()
        .filter(|other| other.body == def.body)
        .count()
        == 1;
    let jointed = topology
        .joints
        .values()
        .any(|joint| joint.bodies.contains(&def.body));
    if !alone || jointed {
        return Err(PhysicsError::InvalidValue(
            "fracture needs one collider and no joints",
        ));
    }
    let state = world
        .body(def.body)
        .ok_or(PhysicsError::MissingBody(def.body))?;
    let Some(pieces) = split_convex(shape, line, min_area_raw)? else {
        return Ok(None);
    };
    let (parent_area2, ..) = first_moments(&core(shape)?)?;
    let limits = &world.config().limits;
    let extent = limits.max_shape_extent;
    let (sin, cos) = sin_cos(state.pose.rotation);
    let spin = i128::from(state.velocity.angular.raw());
    let mut commands = vec![PhysicsCommand::RemoveBody(def.body)];
    for (i, piece) in pieces.iter().enumerate() {
        let vertices = body_frame(piece, def.local_pose)?;
        let (area2, sx, sy) = first_moments(&vertices)?;
        let centre = |a: i128| round_div(a, 3 * area2).map_err(limit).and_then(fx);
        let c = Vec2Fx::new(centre(sx)?, centre(sy)?);
        let relative = vertices.iter().map(|&p| p.sub(c)).collect();
        let Some(relative) = geom::raw::repair_convex(relative) else {
            return Ok(None);
        };
        let far = relative
            .iter()
            .any(|p| p.x.abs() > extent || p.y.abs() > extent);
        if far || !piece_fits(&relative, min_area_raw, limits.max_polygon_vertices) {
            return Ok(None);
        }
        let (area2, n) = second_moment(&relative)?;
        let piece_mass = round_div(i128::from(mass.raw()) * area2, parent_area2).map_err(limit)?;
        let scale = area2
            .checked_mul(area2)
            .and_then(|t| t.checked_mul(18 * ONE * ONE))
            .ok_or(limit(GeomError::OutOfRange))?;
        let inertia = mul_round_div(piece_mass, n, scale).map_err(limit)?;
        let (piece_mass, inertia) = (fx(piece_mass)?, fx(inertia)?);
        if piece_mass <= Fx::ZERO || inertia <= Fx::ZERO {
            return Err(PhysicsError::LimitExceeded("fracture piece mass"));
        }
        let lever = rotate(c, sin, cos);
        let push = |r: Fx| {
            round_div(TAU * spin * i128::from(r.raw()), ONE * ONE)
                .map_err(limit)
                .and_then(fx)
        };
        let velocity = Velocity {
            linear: state
                .velocity
                .linear
                .add(Vec2Fx::new(push(lever.y.neg())?, push(lever.x)?)),
            angular: state.velocity.angular,
        };
        let body = BodyDef {
            kind: BodyKind::Dynamic {
                mass: piece_mass,
                inertia,
                ccd,
                can_sleep,
            },
            pose: Pose {
                position: state.pose.position + lever,
                rotation: state.pose.rotation,
            },
            velocity,
        };
        let collider = ColliderDef {
            body: ids.bodies[i],
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(ConvexShape::Polygon { vertices: relative }),
            ..def.clone()
        };
        commands.push(PhysicsCommand::InsertBody(ids.bodies[i], body));
        commands.push(PhysicsCommand::InsertCollider(ids.colliders[i], collider));
    }
    Ok(Some(commands))
}
