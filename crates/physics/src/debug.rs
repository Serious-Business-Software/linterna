//! Read-only debug geometry for committed physics topology.
//!
//! Every segment comes from the staged topology, so drawing cannot change snapshot bytes,
//! hashes, or future results. Categories are emitted in a fixed order: shapes, then bounds,
//! then joints, each in ascending collider or joint ID order.

use crate::*;

/// Circle outlines use a fixed sixteen-segment approximation, one sixteenth of a turn each.
const CIRCLE_SEGMENTS: u32 = 16;

/// Emits the requested debug categories for the committed topology.
///
/// Contacts and sleeping markers need solver state that `CommandState` does not keep, so those
/// categories emit nothing until a backend with that state supplies its own view.
pub fn debug_draw_state(
    config: &PhysicsConfig,
    state: &CommandState,
    flags: DebugFlags,
    sink: &mut dyn DebugSink,
) {
    if flags.contains(DebugFlags::SHAPES) {
        for def in state.colliders.values() {
            let ColliderShape::Convex(shape) = &def.shape else {
                continue;
            };
            let Some(owner) = state.bodies.get(&def.body) else {
                continue;
            };
            let position = relative(config, owner.pose.position);
            let placed = place_shape(shape, position, owner.pose.rotation, def.local_pose);
            emit_shape(config, &placed, sink);
        }
    }
    if flags.contains(DebugFlags::BOUNDS) {
        for def in state.colliders.values() {
            let ColliderShape::Convex(shape) = &def.shape else {
                continue;
            };
            let Some(owner) = state.bodies.get(&def.body) else {
                continue;
            };
            let position = relative(config, owner.pose.position);
            let placed = place_shape(shape, position, owner.pose.rotation, def.local_pose);
            emit_bounds(config, &placed, sink);
        }
    }
    if flags.contains(DebugFlags::JOINTS) {
        for joint in state.joints.values() {
            let start = anchor(state, joint.bodies[0], joint.anchors[0]);
            let end = anchor(state, joint.bodies[1], joint.anchors[1]);
            if let (Some(start), Some(end)) = (start, end) {
                sink.segment(DebugSegment {
                    start,
                    end,
                    kind: DebugKind::Joint,
                });
            }
        }
    }
}

fn relative(config: &PhysicsConfig, position: WorldPos) -> Vec2Fx {
    match config.relative_raw(position) {
        Ok([x, y]) => Vec2Fx::new(Fx(x as i32), Fx(y as i32)),
        Err(_) => Vec2Fx::ZERO,
    }
}

fn emit(config: &PhysicsConfig, start: Vec2Fx, end: Vec2Fx, sink: &mut dyn DebugSink) {
    sink.segment(DebugSegment {
        start: config.origin.offset(start),
        end: config.origin.offset(end),
        kind: DebugKind::Shape,
    });
}

fn emit_shape(config: &PhysicsConfig, shape: &Convex, sink: &mut dyn DebugSink) {
    let core = shape.core();
    match core.len() {
        0 => (),
        1 => circle(config, core[0], shape.radius(), sink),
        2 => {
            emit(config, core[0], core[1], sink);
            if shape.radius() > Fx::ZERO {
                circle(config, core[0], shape.radius(), sink);
                circle(config, core[1], shape.radius(), sink);
            }
        }
        count => {
            for i in 0..count {
                emit(config, core[i], core[(i + 1) % count], sink);
            }
        }
    }
}

fn circle(config: &PhysicsConfig, center: Vec2Fx, radius: Fx, sink: &mut dyn DebugSink) {
    let points: Vec<Vec2Fx> = (0..CIRCLE_SEGMENTS)
        .map(|i| {
            let (sin, cos) = sin_cos(Angle(i << 28));
            center.add(rotate(Vec2Fx::new(radius, Fx::ZERO), sin, cos))
        })
        .collect();
    for i in 0..CIRCLE_SEGMENTS as usize {
        emit(config, points[i], points[(i + 1) % points.len()], sink);
    }
}

fn emit_bounds(config: &PhysicsConfig, shape: &Convex, sink: &mut dyn DebugSink) {
    let (min, max) = shape.bounds();
    let corners = [
        min,
        Vec2Fx::new(max.x, min.y),
        max,
        Vec2Fx::new(min.x, max.y),
    ];
    for i in 0..corners.len() {
        sink.segment(DebugSegment {
            start: config.origin.offset(corners[i]),
            end: config.origin.offset(corners[(i + 1) % corners.len()]),
            kind: DebugKind::Bounds,
        });
    }
}

fn anchor(state: &CommandState, body: BodyId, offset: Vec2Fx) -> Option<WorldPos> {
    let owner = state.bodies.get(&body)?;
    let (sin, cos) = sin_cos(owner.pose.rotation);
    Some(owner.pose.position.offset(rotate(offset, sin, cos)))
}
