//! Character controller query policy over staged static and kinematic solids.
//!
//! The policy reads the staged topology only. It sweeps the mover with the configured skin,
//! slides along surfaces, marks ground from a downward skin probe, and reports the actual
//! displacement. Dynamic bodies stay with the solver contacts; this view never moves them.

use crate::collide::{contact, dot_raw};
use crate::*;

/// A solid collider placed at its staged pose for character queries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StagedCollider {
    pub id: ColliderId,
    pub body: BodyId,
    pub filter: CollisionFilter,
    pub kind: ColliderKind,
    /// The collider's shape placed in the origin-relative frame.
    pub shape: Convex,
    /// The owner's origin-relative position the shape was placed from.
    pub position: Vec2Fx,
}

/// The kinematic mover a character request controls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharacterMover {
    pub body: BodyId,
    pub filter: CollisionFilter,
    /// The mover's shape placed at `position` in the origin-relative frame.
    pub shape: Convex,
    pub position: Vec2Fx,
}

/// Reads the staged static and kinematic solid colliders in ascending collider-ID order.
///
/// Sensors, dynamic bodies and tile maps are not cast targets for the character policy.
pub fn staged_solids(
    config: &PhysicsConfig,
    state: &CommandState,
) -> Result<Vec<StagedCollider>, PhysicsError> {
    let mut solids = Vec::new();
    for (&id, def) in &state.colliders {
        let owner = state
            .bodies
            .get(&def.body)
            .ok_or(PhysicsError::MissingBody(def.body))?;
        if !matches!(owner.kind, BodyKind::Static | BodyKind::Kinematic)
            || matches!(def.kind, ColliderKind::Sensor)
        {
            continue;
        }
        let ColliderShape::Convex(shape) = &def.shape else {
            continue;
        };
        let position = relative(config, owner.pose.position)?;
        solids.push(StagedCollider {
            id,
            body: def.body,
            filter: def.filter,
            kind: def.kind,
            shape: place_shape(shape, position, owner.pose.rotation, def.local_pose),
            position,
        });
    }
    Ok(solids)
}

/// Resolves one character request against the staged topology.
///
/// The caller commits the reported displacement to the mover's kinematic body. Simultaneous
/// requests are meant to share one staged view and resolve in collider-ID order.
pub fn move_character(
    config: &PhysicsConfig,
    state: &CommandState,
    request: &CharacterMove,
) -> Result<CharacterResult, PhysicsError> {
    let collider = state
        .collider(request.collider)
        .ok_or(PhysicsError::MissingCollider(request.collider))?;
    let owner = state
        .body(collider.body)
        .ok_or(PhysicsError::MissingBody(collider.body))?;
    let ColliderShape::Convex(shape) = &collider.shape else {
        return Err(PhysicsError::InvalidCommand("character tile shape"));
    };
    let position = relative(config, owner.pose.position)?;
    let mover = CharacterMover {
        body: collider.body,
        filter: collider.filter,
        shape: place_shape(shape, position, owner.pose.rotation, collider.local_pose),
        position,
    };
    let solids = staged_solids(config, state)?;
    Ok(resolve(request, &mover, &solids))
}

fn relative(config: &PhysicsConfig, position: WorldPos) -> Result<Vec2Fx, PhysicsError> {
    let [x, y] = config.relative_raw(position)?;
    Ok(Vec2Fx::new(Fx(x as i32), Fx(y as i32)))
}

/// The largest number of slide or contact events one request resolves.
const MAX_SLIDES: usize = 8;

#[derive(Clone, Copy)]
struct SweepHit {
    toi: Fx,
    collider: ColliderId,
    normal: Option<Vec2Fx>,
}

impl SweepHit {
    fn precedes(self, other: Self) -> bool {
        (self.toi, self.collider) < (other.toi, other.collider)
    }
}

/// The shared policy: sweep, slide, probe for support, and snap down while grounded.
pub fn resolve(
    request: &CharacterMove,
    mover: &CharacterMover,
    solids: &[StagedCollider],
) -> CharacterResult {
    let inflated = mover.shape.inflate(request.skin);
    let start = mover.position;
    let mut position = start;
    let mut remaining = request.delta;
    let mut ground = probe(mover, &inflated, solids, request);
    for _ in 0..MAX_SLIDES {
        if remaining == Vec2Fx::ZERO {
            break;
        }
        let placed = inflated.translate(position.sub(start));
        let Some(hit) = sweep(mover, &placed, solids, remaining, request) else {
            position = position.add(remaining);
            break;
        };
        let travel = remaining.scale(hit.toi);
        position = position.add(travel);
        remaining = remaining.sub(travel);
        let Some(normal) = hit.normal else {
            break;
        };
        if !walkable(normal, request.min_ground_dot)
            && ground.is_some()
            && let Some((next, support)) = enter_slope(
                mover, &inflated, solids, position, start, remaining, request,
            )
        {
            position = next;
            ground = Some(support);
            break;
        }
        if walkable(normal, request.min_ground_dot) {
            ground = Some(GroundHit {
                collider: hit.collider,
                normal,
            });
        } else if normal.y > Fx::ZERO {
            // A steep upward face is not a slope the controller climbs.
            break;
        }
        remaining = remaining.sub(normal.scale(dot(remaining, normal)));
    }
    if ground.is_some() && request.delta.y <= Fx::ZERO {
        let placed = inflated.translate(position.sub(start));
        let down = Vec2Fx::new(Fx::ZERO, request.snap_down.neg());
        ground = match probe_direction(mover, &placed, solids, down, request) {
            Some((hit, normal)) if walkable(normal, request.min_ground_dot) => {
                position = position.add(down.scale(hit.toi));
                Some(GroundHit {
                    collider: hit.collider,
                    normal,
                })
            }
            _ => None,
        };
    }
    CharacterResult {
        collider: request.collider,
        moved: position.sub(start),
        ground,
    }
}

/// Lifts a grounded mover over a lateral obstruction onto a walkable slope.
///
/// The full step policy with clearance and support depth follows in its own slice; this entry
/// only accepts a forward cast that lands on a face meeting the ground threshold.
fn enter_slope(
    mover: &CharacterMover,
    inflated: &Convex,
    solids: &[StagedCollider],
    position: Vec2Fx,
    start: Vec2Fx,
    remaining: Vec2Fx,
    request: &CharacterMove,
) -> Option<(Vec2Fx, GroundHit)> {
    let up = Vec2Fx::new(Fx::ZERO, request.max_step_height);
    let placed = inflated.translate(position.sub(start));
    if let Some(hit) = sweep(mover, &placed, solids, up, request) {
        let blocked = hit.normal.is_none_or(|normal| dot(up, normal) < Fx::ZERO);
        if blocked {
            return None;
        }
    }
    let raised = position.add(up);
    let placed = inflated.translate(raised.sub(start));
    let hit = sweep(mover, &placed, solids, remaining, request)?;
    let normal = hit.normal?;
    if !walkable(normal, request.min_ground_dot) {
        return None;
    }
    Some((
        raised.add(remaining.scale(hit.toi)),
        GroundHit {
            collider: hit.collider,
            normal,
        },
    ))
}

/// Whether a support normal is walkable at the configured threshold.
pub fn walkable(normal: Vec2Fx, min_ground_dot: Fx) -> bool {
    i64::from(normal.y.0) >= i64::from(min_ground_dot.raw())
}

fn eligible(solid: &StagedCollider, mover: &CharacterMover, request: &CharacterMove) -> bool {
    if Some(solid.id) == request.drop_through || solid.body == mover.body {
        return false;
    }
    mover.filter.allows(solid.filter)
}

/// The nearest cast hit, ignoring a boundary start that only moves along the surface.
fn sweep(
    mover: &CharacterMover,
    placed: &Convex,
    solids: &[StagedCollider],
    delta: Vec2Fx,
    request: &CharacterMove,
) -> Option<SweepHit> {
    let mut best: Option<SweepHit> = None;
    for solid in solids {
        if !eligible(solid, mover, request) {
            continue;
        }
        let Some(hit) = cast(placed, &solid.shape, delta) else {
            continue;
        };
        if hit.toi == Fx::ZERO
            && let Some(normal) = hit.normal
            && dot(delta, normal) >= Fx::ZERO
        {
            continue;
        }
        let candidate = SweepHit {
            toi: hit.toi,
            collider: solid.id,
            normal: hit.normal,
        };
        if best.is_none_or(|known| candidate.precedes(known)) {
            best = Some(candidate);
        }
    }
    best
}

fn probe(
    mover: &CharacterMover,
    placed: &Convex,
    solids: &[StagedCollider],
    request: &CharacterMove,
) -> Option<GroundHit> {
    let down = Vec2Fx::new(Fx::ZERO, request.skin.neg());
    let (hit, normal) = probe_direction(mover, placed, solids, down, request)?;
    walkable(normal, request.min_ground_dot).then_some(GroundHit {
        collider: hit.collider,
        normal,
    })
}

/// The nearest walkable support below, or the nearest contact normal for an interior start.
fn probe_direction(
    mover: &CharacterMover,
    placed: &Convex,
    solids: &[StagedCollider],
    delta: Vec2Fx,
    request: &CharacterMove,
) -> Option<(SweepHit, Vec2Fx)> {
    let mut best: Option<(SweepHit, Vec2Fx)> = None;
    for solid in solids {
        if !eligible(solid, mover, request) {
            continue;
        }
        let Some(hit) = cast(placed, &solid.shape, delta) else {
            continue;
        };
        let normal = match hit.normal {
            Some(normal) => normal,
            None => match contact(placed, &solid.shape) {
                Some(contact) => contact.normal,
                None => continue,
            },
        };
        let candidate = SweepHit {
            toi: hit.toi,
            collider: solid.id,
            normal: hit.normal,
        };
        if best
            .as_ref()
            .is_none_or(|(known, _)| candidate.precedes(*known))
        {
            best = Some((candidate, normal));
        }
    }
    best
}

fn dot(a: Vec2Fx, b: Vec2Fx) -> Fx {
    Fx((dot_raw(a, b) >> 16) as i32)
}
