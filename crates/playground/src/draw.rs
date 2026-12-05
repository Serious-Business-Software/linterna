//! Plain shapes for every scene.

use crate::scenes::{FLOOR_HALF_WIDTH, world};
use crate::{PlaygroundState, Scene};
use fixed::{Fx, Vec2Fx};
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

pub(crate) fn draw(state: &PlaygroundState, out: &mut DrawList) {
    if state.config.scene == Scene::Drop {
        drop(state, out);
    }
}
