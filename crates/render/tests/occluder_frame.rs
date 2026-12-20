//! Frame building for occluders and shadow-casting lights (`DrawItem::Occluder`, `DrawItem::LightEx`).

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, RenderPlan};
use game::{Color, DrawItem, DrawList, OccluderShape, Space, View};
use render::capture::describe;
use render::draw_list::camera_for_view;
use render::frame::{
    Frame, LightInstance, MAX_OCCLUDER_EDGES, MAX_SHADOW_LIGHTS, OccluderEdge, SHADOW_LIGHT_BIT,
    build_frame,
};
use render::plan::{BackendKind, DeviceCaps, items, lights, occluders, resolve};
use render::present::Camera;

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn vec2(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn camera() -> Camera {
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    };
    camera_for_view(&view, 16.0 / 9.0)
}

fn frame_of(prev: &DrawList, curr: &DrawList, t: f32) -> Frame {
    let mut frame = Frame::default();
    build_frame(prev, curr, t, &camera(), &mut frame);
    frame
}

#[test]
fn light_ex_packs_shadow_bit_only_when_enabled() {
    let mut list = DrawList::default();
    list.push(
        1,
        false,
        DrawItem::LightEx {
            center: pos(2, -1),
            radius: Fx::from_int(5),
            color: Color::Orange,
            intensity: 180,
            shadows: false,
        },
    );
    list.push(
        2,
        false,
        DrawItem::LightEx {
            center: pos(-3, 2),
            radius: Fx::from_int(4),
            color: Color::Yellow,
            intensity: 200,
            shadows: true,
        },
    );
    let frame = frame_of(&list, &list, 1.0);
    assert_eq!(
        frame.lights,
        vec![
            LightInstance {
                pos: [2.0, -1.0],
                radius: 5.0,
                packed: u32::from(Color::Orange.palette_index().unwrap()) | (180 << 8),
            },
            LightInstance {
                pos: [-3.0, 2.0],
                radius: 4.0,
                packed: u32::from(Color::Yellow.palette_index().unwrap())
                    | (200 << 8)
                    | SHADOW_LIGHT_BIT,
            },
        ]
    );
    assert!(frame.batches.is_empty(), "lights make no draw batch");
    const { assert!(MAX_SHADOW_LIGHTS > 0) };
}

#[test]
fn polygon_and_segment_occluders_expand_into_camera_relative_edges_and_interpolate() {
    let mut prev = DrawList::default();
    prev.push(
        1,
        false,
        DrawItem::Occluder {
            origin: pos(0, 0),
            shape: OccluderShape::Polygon(vec![vec2(0, 0), vec2(2, 0), vec2(2, 2)]),
        },
    );
    let mut curr = DrawList::default();
    curr.push(
        1,
        false,
        DrawItem::Occluder {
            origin: pos(4, 0),
            shape: OccluderShape::Polygon(vec![vec2(0, 0), vec2(2, 0), vec2(2, 2)]),
        },
    );
    curr.push(
        2,
        false,
        DrawItem::Occluder {
            origin: pos(-1, 3),
            shape: OccluderShape::Segments(vec![
                [vec2(0, 0), vec2(3, 0)],
                [vec2(1, 1), vec2(1, 1)], // zero-length segment skipped
            ]),
        },
    );
    // Screen-space occluders are ignored.
    curr.push_in(
        Space::Screen,
        3,
        false,
        DrawItem::Occluder {
            origin: pos(100, 100),
            shape: OccluderShape::rect(vec2(10, 10)),
        },
    );

    let frame = frame_of(&prev, &curr, 0.5);
    assert!(frame.batches.is_empty(), "occluders make no draw batch");
    assert_eq!(
        frame.occluders,
        vec![
            OccluderEdge {
                a: [2.0, 0.0],
                b: [4.0, 0.0],
            },
            OccluderEdge {
                a: [4.0, 0.0],
                b: [4.0, 2.0],
            },
            OccluderEdge {
                a: [4.0, 2.0],
                b: [2.0, 0.0],
            },
            OccluderEdge {
                a: [-1.0, 3.0],
                b: [2.0, 3.0],
            },
        ]
    );
}

#[test]
fn occluder_edges_cap_at_max_occluder_edges() {
    let segments = (0..(MAX_OCCLUDER_EDGES + 50))
        .map(|i| [vec2(i as i32, 0), vec2(i as i32, 1)])
        .collect();
    let mut list = DrawList::default();
    list.push(
        1,
        false,
        DrawItem::Occluder {
            origin: pos(0, 0),
            shape: OccluderShape::Segments(segments),
        },
    );
    let frame = frame_of(&list, &list, 1.0);
    assert_eq!(frame.occluders.len(), MAX_OCCLUDER_EDGES);
}

#[test]
fn plan_selects_light_ex_and_occluders_separately_from_visible_items() {
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    };
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view));
    let caps = DeviceCaps {
        max_texture_side: 4096,
        float_render: true,
        backend: BackendKind::Metal,
    };
    let (resolved, warnings) = resolve(&plan, [320, 180], &caps, game::render::Quality::Full);
    assert!(warnings.is_empty());
    let pass = &resolved.passes()[0];

    let mut list = DrawList::default();
    list.push(
        1,
        false,
        DrawItem::LightEx {
            center: pos(1, 0),
            radius: Fx::from_int(4),
            color: Color::White,
            intensity: 200,
            shadows: true,
        },
    );
    list.push(
        2,
        false,
        DrawItem::Occluder {
            origin: pos(3, 0),
            shape: OccluderShape::rect(vec2(1, 2)),
        },
    );
    list.push_in(
        Space::Screen,
        3,
        false,
        DrawItem::Occluder {
            origin: pos(10, 10),
            shape: OccluderShape::rect(vec2(1, 1)),
        },
    );

    let mut select_warnings = Vec::new();
    assert!(items(&resolved, pass, &list, &mut select_warnings).is_empty());
    assert!(select_warnings.is_empty());
    assert_eq!(lights(pass, &list, &view), vec![0]);
    assert_eq!(occluders(&list), vec![1]);

    let summary = describe(&list);
    assert!(
        summary.contains("id 1: x -3.00..5.00, y -4.00..4.00"),
        "{summary}"
    );
    assert!(
        summary.contains("id 2: x 2.00..4.00, y -2.00..2.00"),
        "{summary}"
    );
}
