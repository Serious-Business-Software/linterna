//! A game's list becomes a frame, and its plan becomes passes, with no graphics library in the crate.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{Quality, RenderPlan};
use game::{Color, DrawItem, DrawList, ScreenSetup, Space, View};
use render_core::draw_list::camera_for_view;
use render_core::frame::{Frame, Pipe, build_frame};
use render_core::plan::{BackendKind, DeviceCaps, Pass, resolve_for};
use render_core::present::Camera;

fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

#[test]
fn a_moving_rectangle_is_placed_between_its_two_ticks() {
    let list = |x| {
        let mut l = DrawList::default();
        l.push(
            1,
            false,
            DrawItem::Rect {
                center: at(x, 0),
                half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(1)),
                color: Color::White,
            },
        );
        l
    };
    let camera: Camera = camera_for_view(
        &View {
            center: at(0, 0),
            half_height: Fx::from_int(10),
        },
        1.0,
    );
    let mut frame = Frame::default();
    build_frame(&list(0), &list(4), 0.25, &camera, &mut frame);
    assert_eq!(frame.shapes.len(), 1);
    assert_eq!(frame.shapes[0].pos, [1.0, 0.0]);
    assert_eq!(frame.batches[0].pipe, Pipe::Shapes);
    assert_eq!(frame.batches[0].space, Space::World);
}

#[test]
fn a_plain_plan_resolves_to_the_world_the_screen_and_the_output() {
    let caps = DeviceCaps {
        max_texture_side: 2048,
        float_render: false,
        backend: BackendKind::Other,
    };
    let (resolved, warnings) = resolve_for(
        &RenderPlan::default(),
        [320, 180],
        &caps,
        Quality::Reduced,
        &ScreenSetup::default(),
    );
    assert!(warnings.is_empty());
    let kinds: Vec<_> = resolved
        .passes()
        .iter()
        .map(|p| match p {
            Pass::Camera { rect, .. } => ("world", *rect),
            Pass::Screen { rect } => ("screen", *rect),
            Pass::Output { .. } => ("output", [0; 4]),
            _ => ("other", [0; 4]),
        })
        .collect();
    let whole = [0, 0, 320, 180];
    let want = [("world", whole), ("screen", whole), ("output", [0; 4])];
    assert_eq!(kinds, want);
}
