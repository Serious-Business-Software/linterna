//! Character controller query policy over staged static and kinematic solids and tile maps.
//!
//! The policy reads the staged topology only. It sweeps the mover with the configured skin,
//! slides along surfaces, marks ground from a downward skin probe, and reports the actual
//! displacement. Convex solids and bounded tile maps share the sweep order, while dynamic bodies
//! stay with the solver contacts; this view never moves them.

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
    /// The one-way front normal in the world frame, when this is a one-way platform.
    pub one_way: Option<Vec2Fx>,
}

/// A solid tile-map collider staged for character queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StagedTileMap<'a> {
    pub id: ColliderId,
    pub body: BodyId,
    pub filter: CollisionFilter,
    pub bounds: TileRect,
    /// The canonical ascending solid-cell list inside `bounds`.
    pub solid: &'a [TileCoord],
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

/// Reads the staged static and kinematic convex solid colliders in ascending collider-ID order.
///
/// Sensors and dynamic bodies are not cast targets for the character policy. Tile-map colliders
/// are read separately by [`staged_tile_maps`].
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
        let one_way = match def.kind {
            ColliderKind::OneWay { local_normal } => {
                let (sin, cos) = sin_cos(owner.pose.rotation);
                Some(rotate(local_normal, sin, cos))
            }
            _ => None,
        };
        solids.push(StagedCollider {
            id,
            body: def.body,
            filter: def.filter,
            kind: def.kind,
            shape: place_shape(shape, position, owner.pose.rotation, def.local_pose),
            position,
            one_way,
        });
    }
    Ok(solids)
}

/// Reads the staged static and kinematic solid tile maps in ascending collider-ID order.
///
/// Sensors and dynamic bodies are not cast targets, and a tile map is always solid even if its
/// collider kind is one-way.
pub fn staged_tile_maps(state: &CommandState) -> Result<Vec<StagedTileMap<'_>>, PhysicsError> {
    let mut maps = Vec::new();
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
        let ColliderShape::TileMap { bounds, solid } = &def.shape else {
            continue;
        };
        maps.push(StagedTileMap {
            id,
            body: def.body,
            filter: def.filter,
            bounds: *bounds,
            solid,
        });
    }
    Ok(maps)
}

/// One segment of a static or kinematic edge or chain, placed for character queries.
#[derive(Clone, Debug)]
struct StagedSegment {
    id: ColliderId,
    body: BodyId,
    filter: CollisionFilter,
    index: u32,
    segment: geom::Segment,
}

/// Reads the staged edge and chain segments in ascending collider ID, then segment index.
fn staged_segments(
    config: &PhysicsConfig,
    state: &CommandState,
) -> Result<Vec<StagedSegment>, PhysicsError> {
    let mut segments = Vec::new();
    for (&id, def) in &state.colliders {
        let owner = state
            .bodies
            .get(&def.body)
            .ok_or(PhysicsError::MissingBody(def.body))?;
        if !matches!(owner.kind, BodyKind::Static | BodyKind::Kinematic) {
            continue;
        }
        let position = relative(config, owner.pose.position)?;
        let placed = place_segments(&def.shape, position, owner.pose.rotation, def.local_pose);
        segments.extend(placed.into_iter().map(|(index, segment)| StagedSegment {
            id,
            body: def.body,
            filter: def.filter,
            index,
            segment,
        }));
    }
    Ok(segments)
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
    let tiles = staged_tile_maps(state)?;
    let segments = staged_segments(config, state)?;
    let view = StagedView {
        solids: &solids,
        tiles: &tiles,
        segments: &segments,
        seams: Some(state),
    };
    Ok(resolve_in(request, &mover, view))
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
    tile: Option<TileCoord>,
    /// The segment struck on an edge or chain.
    segment: Option<u32>,
}

#[derive(Clone, Copy)]
struct StagedView<'a, 'b> {
    solids: &'a [StagedCollider],
    tiles: &'a [StagedTileMap<'b>],
    /// Edge and chain segments; one-sided ones are passed from behind by `segment_cast`.
    segments: &'a [StagedSegment],
    /// The staged topology, when known, for keyed tile seams (fixed rule 7).
    seams: Option<&'b CommandState>,
}

impl SweepHit {
    fn precedes(self, other: Self) -> bool {
        (self.toi, self.collider) < (other.toi, other.collider)
    }
}

/// The shared policy over convex solids only: sweep, slide, probe for support, and snap down.
pub fn resolve(
    request: &CharacterMove,
    mover: &CharacterMover,
    solids: &[StagedCollider],
) -> CharacterResult {
    resolve_with_tiles(request, mover, solids, &[])
}

/// The shared policy over convex solids and tile maps.
pub fn resolve_with_tiles(
    request: &CharacterMove,
    mover: &CharacterMover,
    solids: &[StagedCollider],
    tiles: &[StagedTileMap<'_>],
) -> CharacterResult {
    resolve_in(
        request,
        mover,
        StagedView {
            solids,
            tiles,
            segments: &[],
            seams: None,
        },
    )
}

fn resolve_in(
    request: &CharacterMove,
    mover: &CharacterMover,
    view: StagedView,
) -> CharacterResult {
    let inflated = mover.shape.inflate(request.skin);
    let start = mover.position;
    let mut position = start;
    let mut remaining = request.delta;
    let mut ground = probe(mover, &inflated, view, request);
    for _ in 0..MAX_SLIDES {
        if remaining == Vec2Fx::ZERO {
            break;
        }
        let placed = inflated.translate(position.sub(start));
        let Some(hit) = sweep(mover, &placed, view, remaining, request, false) else {
            position = position.add(remaining);
            break;
        };
        let travel = remaining.scale(hit.toi);
        position = position.add(travel);
        remaining = remaining.sub(travel);
        let Some(normal) = hit.normal else {
            break;
        };
        if !walkable(normal, request.min_ground_dot) && ground.is_some() {
            if let Some((next, support)) =
                enter_slope(mover, &inflated, view, position, start, remaining, request)
            {
                position = next;
                ground = Some(support);
                break;
            }
            if let Some((next, support)) =
                try_step(mover, &inflated, view, position, start, remaining, request)
            {
                position = next;
                ground = Some(support);
                break;
            }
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
        ground = match probe_direction(mover, &placed, view, down, request) {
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

/// Lifts a grounded mover over a lateral obstruction onto a walkable slope face.
///
/// Only a sloped forward face qualifies, so a flat step top is left to the full step policy.
fn enter_slope(
    mover: &CharacterMover,
    inflated: &Convex,
    view: StagedView<'_, '_>,
    position: Vec2Fx,
    start: Vec2Fx,
    remaining: Vec2Fx,
    request: &CharacterMove,
) -> Option<(Vec2Fx, GroundHit)> {
    let up = Vec2Fx::new(Fx::ZERO, request.max_step_height);
    let placed = inflated.translate(position.sub(start));
    if let Some(hit) = sweep(mover, &placed, view, up, request, false)
        && hit.normal.is_none_or(|normal| dot(up, normal) < Fx::ZERO)
    {
        return None;
    }
    let raised = position.add(up);
    let placed = inflated.translate(raised.sub(start));
    let hit = sweep(mover, &placed, view, remaining, request, false)?;
    let normal = hit.normal?;
    if !walkable(normal, request.min_ground_dot) || normal.y >= Fx(60_000) {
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

/// Advances over walkable faces only, sliding tangentially at each contact.
fn advance_walkable(
    inflated: &Convex,
    view: StagedView<'_, '_>,
    mover: &CharacterMover,
    from: Vec2Fx,
    start: Vec2Fx,
    remaining: Vec2Fx,
    request: &CharacterMove,
) -> Option<Vec2Fx> {
    let mut position = from;
    let mut remaining = remaining;
    for _ in 0..MAX_SLIDES {
        if remaining == Vec2Fx::ZERO {
            break;
        }
        let placed = inflated.translate(position.sub(start));
        let Some(hit) = sweep(mover, &placed, view, remaining, request, true) else {
            return Some(position.add(remaining));
        };
        let normal = hit.normal?;
        if !walkable(normal, request.min_ground_dot) {
            return None;
        }
        let travel = remaining.scale(hit.toi);
        position = position.add(travel);
        remaining = remaining.sub(travel);
        remaining = remaining.sub(normal.scale(dot(remaining, normal)));
    }
    Some(position)
}

/// Tries a step over a grounded lateral obstruction: up, forward, then down.
///
/// The lift needs headroom, the forward cast must be free or land on a walkable face, and the
/// downward landing must be walkable and offer support across `min_step_depth`.
fn try_step(
    mover: &CharacterMover,
    inflated: &Convex,
    view: StagedView<'_, '_>,
    position: Vec2Fx,
    start: Vec2Fx,
    remaining: Vec2Fx,
    request: &CharacterMove,
) -> Option<(Vec2Fx, GroundHit)> {
    let up = Vec2Fx::new(Fx::ZERO, request.max_step_height);
    let placed = inflated.translate(position.sub(start));
    if let Some(hit) = sweep(mover, &placed, view, up, request, false)
        && hit.normal.is_none_or(|normal| dot(up, normal) < Fx::ZERO)
    {
        return None;
    }
    let raised = position.add(up);
    let forward = advance_walkable(inflated, view, mover, raised, start, remaining, request)?;
    let placed = inflated.translate(forward.sub(start));
    let down = Vec2Fx::new(Fx::ZERO, request.max_step_height.add(request.skin).neg());
    let hit = sweep(mover, &placed, view, down, request, false)?;
    let normal = hit.normal?;
    if !walkable(normal, request.min_ground_dot) {
        return None;
    }
    // An edge or chain offers support across all of its segments.
    let chain = view
        .segments
        .iter()
        .filter(|staged| staged.id == hit.collider);
    let target = match (hit.tile, hit.segment) {
        (Some(tile), _) => tile_shape(tile),
        (None, Some(_)) => Convex::from_parts_unchecked(
            chain
                .flat_map(|staged| [staged.segment.a, staged.segment.b])
                .collect(),
            Fx::ZERO,
        ),
        (None, None) => view
            .solids
            .iter()
            .find(|solid| solid.id == hit.collider)?
            .shape
            .clone(),
    };
    let landing = forward.add(down.scale(hit.toi));
    if support_depth(&target, landing, remaining) < request.min_step_depth {
        return None;
    }
    Some((
        landing,
        GroundHit {
            collider: hit.collider,
            normal,
        },
    ))
}

/// Horizontal support ahead of `point` on a target's bounds, along the movement direction.
fn support_depth(target: &Convex, point: Vec2Fx, direction: Vec2Fx) -> Fx {
    let (min, max) = target.bounds();
    let edge = if direction.x >= Fx::ZERO {
        max.x.sub(point.x)
    } else {
        point.x.sub(min.x)
    };
    edge.max(Fx::ZERO)
}

/// Whether a support normal is walkable at the configured threshold.
pub fn walkable(normal: Vec2Fx, min_ground_dot: Fx) -> bool {
    i64::from(normal.y.0) >= i64::from(min_ground_dot.raw())
}

/// The furthest point of a shape along `normal`, in the origin-relative frame.
fn support(shape: &Convex, normal: Vec2Fx) -> Fx {
    let highest = shape
        .core()
        .iter()
        .map(|&point| dot_raw(point, normal) >> 16)
        .max()
        .unwrap_or_default();
    Fx(highest as i32).add(shape.radius())
}

/// Whether a one-way platform is far enough behind its front plane to be ignored.
///
/// `mover` is inflated by `skin`. A mover wholly behind the plane passes when its inflated front is
/// more than the skin behind it. A mover partway through, with its core reaching past the plane,
/// passes when its core's feet are more than the skin behind it; feet within the skin land.
fn one_way_passed(solid: &StagedCollider, normal: Vec2Fx, mover: &Convex, skin: Fx) -> bool {
    let plane = support(&solid.shape, normal);
    let front = support(mover, normal).sub(plane);
    front < skin.neg() || (front > skin && feet_behind(mover, normal, plane, skin))
}

/// A one-way platform's front normal when the core of the inflated `mover` reaches past its front
/// plane, the side it lands from.
fn landing_normal(solid: &StagedCollider, mover: &Convex, skin: Fx) -> Option<Vec2Fx> {
    let normal = solid.one_way?;
    (support(mover, normal).sub(support(&solid.shape, normal)) > skin).then_some(normal)
}

/// Whether the core feet of an inflated mover, its lowest core point along `normal`, lie more
/// than the skin behind the plane at `plane` along `normal`.
fn feet_behind(mover: &Convex, normal: Vec2Fx, plane: Fx, skin: Fx) -> bool {
    let back = Vec2Fx::new(normal.x.neg(), normal.y.neg());
    let feet = support(mover, back).neg().add(skin);
    feet.sub(plane) < skin.neg()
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
    view: StagedView<'_, '_>,
    delta: Vec2Fx,
    request: &CharacterMove,
    ignore_along: bool,
) -> Option<SweepHit> {
    let mut best: Option<SweepHit> = None;
    for solid in view.solids {
        if !eligible(solid, mover, request) {
            continue;
        }
        if let Some(normal) = solid.one_way
            && one_way_passed(solid, normal, placed, request.skin)
        {
            continue;
        }
        let Some(mut hit) = cast(placed, &solid.shape, delta) else {
            continue;
        };
        // A one-way platform that was not passed holds a mover reaching past its front plane at
        // that plane, even from a start that overlaps it: only motion into the plane is stopped.
        hit.normal = hit.normal.or(landing_normal(solid, placed, request.skin));
        if let Some(normal) = hit.normal
            && dot(delta, normal) >= Fx::ZERO
            && (ignore_along || hit.toi == Fx::ZERO)
        {
            continue;
        }
        let candidate = SweepHit {
            toi: hit.toi,
            collider: solid.id,
            normal: hit.normal,
            tile: None,
            segment: None,
        };
        if best.is_none_or(|known| candidate.precedes(known)) {
            best = Some(candidate);
        }
    }
    for tile in view.tiles {
        if !tile_eligible(*tile, mover) {
            continue;
        }
        let Some(hit) = cast_tile_map_where(placed, tile.bounds, tile.solid, delta, |hit| {
            !tile_hit_is_internal(*tile, hit, view.seams)
                && hit
                    .hit
                    .normal
                    .is_none_or(|normal| dot(delta, normal) < Fx::ZERO)
        }) else {
            continue;
        };
        let candidate = SweepHit {
            toi: hit.hit.toi,
            collider: tile.id,
            normal: hit.hit.normal,
            tile: Some(hit.tile),
            segment: None,
        };
        if best.is_none_or(|known| candidate.precedes(known)) {
            best = Some(candidate);
        }
    }
    for (candidate, _) in segment_hits(mover, placed, view, delta, request) {
        if let Some(normal) = candidate.normal
            && dot(delta, normal) >= Fx::ZERO
            && (ignore_along || candidate.toi == Fx::ZERO)
        {
            continue;
        }
        if best.is_none_or(|known| candidate.precedes(known)) {
            best = Some(candidate);
        }
    }
    best
}

/// Casts against every eligible staged segment in order, with the contact normal standing in
/// for a time-zero overlap. Lower segments win ties because `precedes` is strict.
fn segment_hits<'v>(
    mover: &'v CharacterMover,
    placed: &'v Convex,
    view: StagedView<'v, '_>,
    delta: Vec2Fx,
    request: &'v CharacterMove,
) -> impl Iterator<Item = (SweepHit, Option<Vec2Fx>)> + 'v {
    view.segments.iter().filter_map(move |staged| {
        if Some(staged.id) == request.drop_through
            || staged.body == mover.body
            || !mover.filter.allows(staged.filter)
        {
            return None;
        }
        let segment = &staged.segment;
        let mut hit = geom::segment_cast(placed, segment, delta)?;
        if segment.sided == Sidedness::One && hit.normal.is_none() {
            // Partway through a one-sided segment: feet more than the skin behind its line pass,
            // and feet within the skin land on its front, as for a convex one-way platform.
            let front = geom::front_normal(segment.a, segment.b);
            if feet_behind(placed, front, dot(segment.a, front), request.skin) {
                return None;
            }
            hit.normal = Some(front);
        }
        let normal = hit
            .normal
            .or_else(|| geom::segment_contact(placed, segment).map(|c| c.normal));
        let candidate = SweepHit {
            toi: hit.toi,
            collider: staged.id,
            normal: hit.normal,
            tile: None,
            segment: Some(staged.index),
        };
        Some((candidate, normal))
    })
}

fn tile_eligible(tile: StagedTileMap<'_>, mover: &CharacterMover) -> bool {
    tile.body != mover.body && mover.filter.allows(tile.filter)
}

/// Whether a tile hit lands on a face shared with another solid cell of the same map.
///
/// A continuous wall is stored as adjacent cells, so its internal seams are not union-boundary
/// faces. Ignoring those hits keeps a near-wall slide from catching on a cell corner.
fn tile_hit_is_internal(
    tile: StagedTileMap<'_>,
    hit: TileCastHit,
    seams: Option<&CommandState>,
) -> bool {
    hit.hit.normal.is_some_and(|normal| match seams {
        Some(state) => seam_is_internal(state, tile.id, hit.tile, normal),
        None => tile_face_is_internal(tile.solid, hit.tile, normal),
    })
}

fn probe(
    mover: &CharacterMover,
    placed: &Convex,
    view: StagedView<'_, '_>,
    request: &CharacterMove,
) -> Option<GroundHit> {
    let down = Vec2Fx::new(Fx::ZERO, request.skin.neg());
    let (hit, normal) = probe_direction(mover, placed, view, down, request)?;
    walkable(normal, request.min_ground_dot).then_some(GroundHit {
        collider: hit.collider,
        normal,
    })
}

/// The nearest walkable support below, or the nearest contact normal for an interior start.
fn probe_direction(
    mover: &CharacterMover,
    placed: &Convex,
    view: StagedView<'_, '_>,
    delta: Vec2Fx,
    request: &CharacterMove,
) -> Option<(SweepHit, Vec2Fx)> {
    let mut best: Option<(SweepHit, Vec2Fx)> = None;
    for solid in view.solids {
        if !eligible(solid, mover, request) {
            continue;
        }
        if let Some(normal) = solid.one_way
            && one_way_passed(solid, normal, placed, request.skin)
        {
            continue;
        }
        let Some(hit) = cast(placed, &solid.shape, delta) else {
            continue;
        };
        let normal = match hit.normal.or(landing_normal(solid, placed, request.skin)) {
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
            tile: None,
            segment: None,
        };
        if best
            .as_ref()
            .is_none_or(|(known, _)| candidate.precedes(*known))
        {
            best = Some((candidate, normal));
        }
    }
    for tile in view.tiles {
        if !tile_eligible(*tile, mover) {
            continue;
        }
        let Some(hit) = cast_tile_map(placed, tile.bounds, tile.solid, delta) else {
            continue;
        };
        let normal = match hit.hit.normal {
            Some(normal) => normal,
            None => match tile_map_contacts(placed, tile.bounds, tile.solid)
                .into_iter()
                .find(|entry| entry.tile == hit.tile)
            {
                Some(entry) => entry.contact.normal,
                None => continue,
            },
        };
        let candidate = SweepHit {
            toi: hit.hit.toi,
            collider: tile.id,
            normal: hit.hit.normal,
            tile: Some(hit.tile),
            segment: None,
        };
        if best
            .as_ref()
            .is_none_or(|(known, _)| candidate.precedes(*known))
        {
            best = Some((candidate, normal));
        }
    }
    for (candidate, normal) in segment_hits(mover, placed, view, delta, request) {
        if let Some(normal) = normal
            && best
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
