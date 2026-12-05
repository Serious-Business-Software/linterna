//! Plain shapes for every scene.

use crate::scenes::{
    BALL_ID, BOUNCE_RADII, FLOOR_HALF_WIDTH, SLIDE_ANGLE, SLIDE_FLOOR_HALF_WIDTH, SLIDE_FLOOR_TOP,
    SLIDE_RAMP_CENTER_RAW, SLIDE_RAMP_HALF, SLIDE_RIGHT_WALL_X, SLIDE_WALL_CENTER_Y,
    SLIDE_WALL_HALF_HEIGHT, SLIDE_WALL_X, STACK_CEILING_CENTER_Y, STACK_CEILING_HALF, STACK_SIZE,
    STACK_WALL_CENTER_Y, STACK_WALL_HALF, STACK_WALL_HALF_HEIGHT, STACK_WALL_X, WALK_RAMP_CENTER,
    WALK_RAMP_HALF, WALK_RAMP_LIFT, WALK_SLOPE_ANGLE, WALKER_ID, walker_solid, world,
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

fn drop(state: &PlaygroundState, out: &mut DrawList) {
    floor(out);
    ball(out, 0, BodyId(2), Fx(32_768), Color::Orange, state);
}

fn bounce(state: &PlaygroundState, out: &mut DrawList) {
    floor(out);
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
            out.push(
                100 + id as u32,
                false,
                DrawItem::RectEx {
                    center: body.pose.position,
                    half: Vec2Fx::new(Fx(32_768), Fx(32_768)),
                    angle: Angle(body.pose.rotation.0),
                    scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
                    color,
                },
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
            out.push(
                100 + id as u32,
                false,
                DrawItem::Rect {
                    center: body.pose.position,
                    half: Vec2Fx::new(Fx(32_768), Fx(32_768)),
                    color,
                },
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
    for tile in walker_solid() {
        out.push(
            1000 + tile.x as u32 * 8 + tile.y as u32,
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(
                    Fx::from_int(tile.x).add(Fx(32_768)),
                    Fx::from_int(tile.y).add(Fx(32_768)),
                ),
                half: Vec2Fx::new(Fx(32_768), Fx(32_768)),
                color: Color::Blue,
            },
        );
    }
    out.push(
        2,
        false,
        DrawItem::RectEx {
            center: world(WALK_RAMP_CENTER.0, WALK_RAMP_CENTER.1)
                .offset(Vec2Fx::new(Fx::ZERO, WALK_RAMP_LIFT)),
            half: Vec2Fx::new(Fx(WALK_RAMP_HALF), Fx(32_768)),
            angle: Angle(WALK_SLOPE_ANGLE.0),
            scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
            color: Color::Blue,
        },
    );
    ball(out, 30, BodyId(WALKER_ID), Fx(26_214), Color::Green, state);
}

pub(crate) fn draw(state: &PlaygroundState, out: &mut DrawList) {
    match state.config.scene {
        Scene::Drop => drop(state, out),
        Scene::Bounce => bounce(state, out),
        Scene::Slide => slide(state, out),
        Scene::Stack => stack(state, out),
        Scene::Walker => walker(state, out),
        _ => {}
    }
}
