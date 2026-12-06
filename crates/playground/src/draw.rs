//! Plain shapes for every scene.

use crate::scenes::{
    BALL_ID, BOUNCE_RADII, BULLET_BALLS, BULLET_RADIUS, DROP_WALL_CENTER_Y, DROP_WALL_HALF,
    DROP_WALL_X, FLOOR_HALF_WIDTH, SLIDE_ANGLE, SLIDE_FLOOR_HALF_WIDTH, SLIDE_FLOOR_TOP,
    SLIDE_RAMP_CENTER_RAW, SLIDE_RAMP_HALF, SLIDE_RIGHT_WALL_X, SLIDE_WALL_CENTER_Y,
    SLIDE_WALL_HALF_HEIGHT, SLIDE_WALL_X, STACK_CEILING_CENTER_Y, STACK_CEILING_HALF, STACK_SIZE,
    STACK_WALL_CENTER_Y, STACK_WALL_HALF, STACK_WALL_HALF_HEIGHT, STACK_WALL_X,
    WALK_RAMP_CENTER_RAW, WALK_RAMP_HALF, WALK_SLOPE_ANGLE, WALK_TILE_DRAW_HALF, WALKER_ID,
    bullet_solid, walker_solid, world,
};
use crate::{PlaygroundState, Scene};
use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::{Color, DrawItem, DrawList};
use physics::BodyId;

fn floor(out: &mut DrawList) {
    out.push(
        1,
        false,
        DrawItem::Rect {
            center: world(0, 0).offset(Vec2Fx::new(Fx::ZERO, Fx(-32_768))),
            half: Vec2Fx::new(Fx::from_int(FLOOR_HALF_WIDTH), Fx(32_768)),
            color: Color::Blue,
        },
    );
}

/// The width of the dark border drawn around every box, in raw world units (about 3 pixels at 720p).
const BORDER: Fx = Fx(4_588);

/// A box as a dark border with a smaller fill on top, both turned by `angle`, so touching boxes stay distinct.
fn boxed(out: &mut DrawList, id: u32, center: WorldPos, half: Vec2Fx, angle: Angle, color: Color) {
    let scale = Vec2Fx::new(Fx::ONE, Fx::ONE);
    out.push(
        id,
        false,
        DrawItem::RectEx {
            center,
            half,
            angle,
            scale,
            color: Color::Black,
        },
    );
    out.push(
        id + 10_000,
        false,
        DrawItem::RectEx {
            center,
            half: Vec2Fx::new(half.x.sub(BORDER), half.y.sub(BORDER)),
            angle,
            scale,
            color,
        },
    );
}

fn ball(
    out: &mut DrawList,
    id: u32,
    body: BodyId,
    radius: Fx,
    color: Color,
    state: &PlaygroundState,
) {
    if let Some(body) = state.world.body(body) {
        let color = if body.sleeping { Color::Dim } else { color };
        out.push(
            100 + id,
            false,
            DrawItem::Circle {
                center: body.pose.position,
                radius,
                color,
            },
        );
    }
}

/// Each trail as dots that grow and brighten from oldest to newest, drawn under the balls.
fn trails(state: &PlaygroundState, out: &mut DrawList) {
    let origin = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
    for (ball, trail) in state.trails.iter().enumerate() {
        let len = trail.len() as i32;
        for (index, [x, y]) in trail.iter().enumerate() {
            let age = len - index as i32;
            let color = if age * 2 > len {
                Color::Dim
            } else {
                Color::Gray
            };
            out.push(
                5_000 + (ball as u32) * 100 + index as u32,
                true,
                DrawItem::Circle {
                    center: origin.offset(Vec2Fx::new(Fx(*x), Fx(*y))),
                    radius: Fx(2_000 + 6_000 * (len - age + 1) / len.max(1)),
                    color,
                },
            );
        }
    }
}

fn drop(state: &PlaygroundState, out: &mut DrawList) {
    floor(out);
    for (id, x) in [(20, DROP_WALL_X), (21, DROP_WALL_X.neg())] {
        out.push(
            id,
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(x, DROP_WALL_CENTER_Y),
                half: DROP_WALL_HALF,
                color: Color::Blue,
            },
        );
    }
    trails(state, out);
    ball(out, 0, BodyId(2), Fx(32_768), Color::Orange, state);
}

fn bounce(state: &PlaygroundState, out: &mut DrawList) {
    floor(out);
    trails(state, out);
    for (index, radius) in BOUNCE_RADII.into_iter().enumerate() {
        let id = 2 + index as u64;
        ball(
            out,
            index as u32,
            BodyId(id),
            Fx(radius),
            Color::Cyan,
            state,
        );
    }
}

fn slide(state: &PlaygroundState, out: &mut DrawList) {
    out.push(
        10,
        false,
        DrawItem::Rect {
            center: WorldPos::from_units(Fx::ZERO, SLIDE_FLOOR_TOP.sub(Fx(32_768))),
            half: Vec2Fx::new(SLIDE_FLOOR_HALF_WIDTH, Fx(32_768)),
            color: Color::Blue,
        },
    );
    out.push(
        11,
        false,
        DrawItem::Rect {
            center: WorldPos::from_units(SLIDE_WALL_X, SLIDE_WALL_CENTER_Y),
            half: Vec2Fx::new(Fx(32_768), SLIDE_WALL_HALF_HEIGHT),
            color: Color::Blue,
        },
    );
    out.push(
        12,
        false,
        DrawItem::Rect {
            center: WorldPos::from_units(SLIDE_RIGHT_WALL_X, SLIDE_WALL_CENTER_Y),
            half: Vec2Fx::new(Fx(32_768), SLIDE_WALL_HALF_HEIGHT),
            color: Color::Blue,
        },
    );
    out.push(
        2,
        false,
        DrawItem::RectEx {
            center: WorldPos::from_units(Fx(SLIDE_RAMP_CENTER_RAW.0), Fx(SLIDE_RAMP_CENTER_RAW.1)),
            half: Vec2Fx::new(SLIDE_RAMP_HALF, Fx(32_768)),
            angle: Angle(SLIDE_ANGLE.0),
            scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
            color: Color::Blue,
        },
    );
    for id in 3..=5 {
        if let Some(body) = state.world.body(BodyId(id)) {
            let color = if body.sleeping {
                Color::Dim
            } else {
                Color::Yellow
            };
            boxed(
                out,
                100 + id as u32,
                body.pose.position,
                Vec2Fx::new(Fx(32_768), Fx(32_768)),
                Angle(body.pose.rotation.0),
                color,
            );
        }
    }
}

fn stack(state: &PlaygroundState, out: &mut DrawList) {
    floor(out);
    for (id, x) in [(10, STACK_WALL_X), (11, STACK_WALL_X.neg())] {
        out.push(
            id,
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(x, STACK_WALL_CENTER_Y),
                half: Vec2Fx::new(STACK_WALL_HALF, STACK_WALL_HALF_HEIGHT),
                color: Color::Blue,
            },
        );
    }
    for id in 2..2 + STACK_SIZE {
        if let Some(body) = state.world.body(BodyId(id)) {
            let color = if body.sleeping {
                Color::Dim
            } else {
                Color::Yellow
            };
            boxed(
                out,
                100 + id as u32,
                body.pose.position,
                Vec2Fx::new(Fx(32_768), Fx(32_768)),
                Angle(body.pose.rotation.0),
                color,
            );
        }
    }
    out.push(
        12,
        false,
        DrawItem::Rect {
            center: WorldPos::from_units(Fx::ZERO, STACK_CEILING_CENTER_Y),
            half: STACK_CEILING_HALF,
            color: Color::Blue,
        },
    );
    ball(out, 20, BodyId(BALL_ID), Fx(32_768), Color::Orange, state);
}

fn walker(state: &PlaygroundState, out: &mut DrawList) {
    // The slope first: the floor tiles drawn over it hide the part below the floor.
    out.push(
        2,
        false,
        DrawItem::RectEx {
            center: WorldPos::from_units(Fx(WALK_RAMP_CENTER_RAW.0), Fx(WALK_RAMP_CENTER_RAW.1)),
            half: Vec2Fx::new(WALK_RAMP_HALF, Fx(32_768)),
            angle: Angle(WALK_SLOPE_ANGLE.0),
            scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
            color: Color::Blue,
        },
    );
    for (index, tile) in walker_solid().into_iter().enumerate() {
        out.push(
            1000 + index as u32,
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(
                    Fx::from_int(tile.x).add(Fx(32_768)),
                    Fx::from_int(tile.y).add(Fx(32_768)),
                ),
                half: Vec2Fx::new(WALK_TILE_DRAW_HALF, WALK_TILE_DRAW_HALF),
                color: Color::Blue,
            },
        );
    }
    if let Some(body) = state.world.body(BodyId(WALKER_ID)) {
        let center = body.pose.position;
        let radius = Fx(18_350);
        let shaft = Fx(13_107);
        let direction = Fx::from_int(state.walker_dir);
        out.push(
            3000,
            false,
            DrawItem::RectEx {
                center,
                half: Vec2Fx::new(radius, shaft),
                angle: Angle(0),
                scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
                color: Color::Green,
            },
        );
        for (id, y) in [(3001, shaft), (3002, shaft.neg())] {
            out.push(
                id,
                false,
                DrawItem::Circle {
                    center: center.offset(Vec2Fx::new(Fx::ZERO, y)),
                    radius,
                    color: Color::Green,
                },
            );
        }
        let eye_x = direction.mul(Fx(6_554));
        for (id, y) in [(3003, Fx(10_486)), (3004, Fx(-10_486))] {
            out.push(
                id,
                false,
                DrawItem::Circle {
                    center: center.offset(Vec2Fx::new(eye_x, y)),
                    radius: Fx(2_949),
                    color: Color::Black,
                },
            );
        }
        out.push(
            3005,
            false,
            DrawItem::RectEx {
                center: center.offset(Vec2Fx::new(direction.mul(Fx(10_486)), Fx(-3_277))),
                half: Vec2Fx::new(Fx(3_932), Fx(984)),
                angle: Angle(0),
                scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
                color: Color::Black,
            },
        );
    }
}

fn bullet(state: &PlaygroundState, out: &mut DrawList) {
    for (index, tile) in bullet_solid().into_iter().enumerate() {
        out.push(
            1000 + index as u32,
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(
                    Fx::from_int(tile.x).add(Fx(32_768)),
                    Fx::from_int(tile.y).add(Fx(32_768)),
                ),
                half: Vec2Fx::new(WALK_TILE_DRAW_HALF, WALK_TILE_DRAW_HALF),
                color: Color::Blue,
            },
        );
    }
    trails(state, out);
    for (index, id) in BULLET_BALLS.into_iter().enumerate() {
        ball(
            out,
            index as u32,
            BodyId(id),
            BULLET_RADIUS,
            Color::Orange,
            state,
        );
    }
}

pub(crate) fn draw(state: &PlaygroundState, out: &mut DrawList) {
    match state.config.scene {
        Scene::Drop => drop(state, out),
        Scene::Bounce => bounce(state, out),
        Scene::Slide => slide(state, out),
        Scene::Stack => stack(state, out),
        Scene::Walker => walker(state, out),
        Scene::Bullet => bullet(state, out),
    }
}
