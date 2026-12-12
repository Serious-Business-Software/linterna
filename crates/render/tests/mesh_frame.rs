//! Polygons and strokes become coloured triangles in the frame's mesh pipe: a polygon's triangles
//! as indexed, each stroke segment as a quad of the stroke's width, a bevel on the outside of each
//! join, and nothing for clear colours, zero widths or indices past the points.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{DrawItem, DrawList, Rgba, StrokeRing, View};
use render::draw_list::camera_for_view;
use render::frame::{Frame, Pipe, build_frame};
use render::mesh::MeshVertex;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn frame(items: Vec<DrawItem>) -> Frame {
    let mut list = DrawList::default();
    for (i, item) in items.into_iter().enumerate() {
        list.push(i as u32 + 1, false, item);
    }
    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(100),
    };
    let camera = camera_for_view(&view, 16.0 / 9.0);
    let mut out = Frame::default();
    build_frame(&list, &list, 1.0, &camera, &mut out);
    out
}

fn polygon(origin: [i32; 2], points: Vec<Vec2Fx>, indices: Vec<u32>, color: Rgba) -> DrawItem {
    DrawItem::Polygon {
        origin: WorldPos::from_units(Fx::from_int(origin[0]), Fx::from_int(origin[1])),
        points,
        indices,
        color,
        layer: 0,
    }
}

fn stroke(rings: Vec<StrokeRing>, width: i32, color: Rgba) -> DrawItem {
    DrawItem::Polyline {
        origin: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        rings,
        width: Fx::from_int(width),
        color,
        layer: 0,
    }
}

fn positions(vs: &[MeshVertex]) -> Vec<[f32; 2]> {
    vs.iter().map(|m| m.pos).collect()
}

/// Twice the signed area of a triangle.
fn area2(t: &[[f32; 2]]) -> f32 {
    (t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[1][1] - t[0][1]) * (t[2][0] - t[0][0])
}

#[test]
fn polygons_and_strokes_become_mesh_triangles() {
    let red = Rgba::new(200, 10, 10, 255);
    let square = vec![v(0, 0), v(4, 0), v(4, 4), v(0, 4)];
    let out = frame(vec![polygon(
        [10, 20],
        square.clone(),
        vec![0, 1, 2, 0, 2, 3],
        red,
    )]);
    assert_eq!(out.batches.len(), 1);
    assert_eq!(out.batches[0].pipe, Pipe::Mesh);
    assert_eq!(out.batches[0].range, 0..6);
    assert!(out.meshes.iter().all(|m| m.color == red.packed()));
    assert_eq!(
        positions(&out.meshes),
        vec![
            [10.0, 20.0],
            [14.0, 20.0],
            [14.0, 24.0],
            [10.0, 20.0],
            [14.0, 24.0],
            [10.0, 24.0]
        ]
    );

    // An open L of two segments, width 2: two quads and one bevel on the outside of the left turn.
    let open = StrokeRing {
        points: vec![v(0, 0), v(10, 0), v(10, 10)],
        closed: false,
    };
    let out = frame(vec![stroke(vec![open.clone()], 2, red)]);
    assert_eq!(out.meshes.len(), 3 * (2 * 2 + 1));
    let all = positions(&out.meshes);
    let quads = &all[..12];
    assert!(
        quads
            .iter()
            .all(|p| p[0] >= 0.0 && p[0] <= 11.0 && p[1] >= -1.0 && p[1] <= 10.0)
    );
    // Both quads end at the inner corner (9, 1) where their offset edges cross, so they are
    // trapezoids of 19 each, and the bevel runs from that corner to the two outer corners.
    let covered: f32 = quads.chunks(3).map(|t| area2(t).abs() / 2.0).sum();
    assert_eq!(covered, 2.0 * 19.0);
    let bevel = &all[12..];
    assert_eq!(bevel, &[[9.0, 1.0], [10.0, -1.0], [11.0, 0.0]]);
    // No triangle covers another: the summed area is exactly the strip's, the outline
    // (0,1) (0,-1) (10,-1) (11,0) (11,10) (9,10) (9,1), which is 39.5, and every triangle
    // keeps the same winding, so none folds back over a neighbour.
    let total: f32 = all.chunks(3).map(|t| area2(t).abs() / 2.0).sum();
    assert_eq!(total, 39.5);
    assert!(all.chunks(3).all(|t| area2(t) > 0.0));

    // Closed, the same three points add the closing segment and a bevel at every corner.
    let closed = StrokeRing {
        closed: true,
        ..open.clone()
    };
    let out = frame(vec![stroke(vec![closed], 2, red)]);
    assert_eq!(out.meshes.len(), 3 * (3 * 2 + 3));

    // A holed shape's stroke: every ring of the one item is stroked under one batch.
    let ring = |x0: i32, y0: i32, s: i32| StrokeRing {
        points: vec![v(x0, y0), v(x0 + s, y0), v(x0 + s, y0 + s), v(x0, y0 + s)],
        closed: true,
    };
    let out = frame(vec![stroke(
        vec![ring(0, 0, 20), ring(4, 4, 4), ring(12, 12, 4)],
        1,
        red,
    )]);
    assert_eq!(out.batches.len(), 1);
    assert_eq!(out.meshes.len(), 3 * 3 * (4 * 2 + 4));

    // Polygons and strokes in a row share the mesh batch; ranges index the vertices.
    let out = frame(vec![
        polygon([0, 0], square.clone(), vec![0, 1, 2], red),
        stroke(vec![open.clone()], 2, red),
    ]);
    assert_eq!(out.batches.len(), 1);
    assert_eq!(out.batches[0].range, 0..18);

    // Nothing for a clear colour, a zero width, an index past the points or a lone point.
    let clear = Rgba::new(200, 10, 10, 0);
    let out = frame(vec![
        polygon([0, 0], square.clone(), vec![0, 1, 2], clear),
        polygon([0, 0], square.clone(), vec![0, 1, 9], red),
        stroke(vec![open.clone()], 0, red),
        stroke(vec![open], 2, clear),
        stroke(
            vec![StrokeRing {
                points: vec![v(3, 3)],
                closed: true,
            }],
            2,
            red,
        ),
    ]);
    assert!(out.meshes.is_empty());
}
