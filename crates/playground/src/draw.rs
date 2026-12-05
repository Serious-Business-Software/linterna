//! Plain shapes for every scene.

use crate::scenes::{BALL_ID, BOUNCE_RADII, FLOOR_HALF_WIDTH, SLIDE_ANGLE, STACK_SIZE, world};
use crate::{PlaygroundState, Scene};
use fixed::{Angle, Fx, Vec2Fx};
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
        2,
        false,
        DrawItem::RectEx {
            center: world(0, 1),
            half: Vec2Fx::new(Fx::from_int(9), Fx(32_768)),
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
    ball(out, 20, BodyId(BALL_ID), Fx(32_768), Color::Orange, state);
}

pub(crate) fn draw(state: &PlaygroundState, out: &mut DrawList) {
    match state.config.scene {
        Scene::Drop => drop(state, out),
        Scene::Bounce => bounce(state, out),
        Scene::Slide => slide(state, out),
        Scene::Stack => stack(state, out),
        _ => {}
    }
}
