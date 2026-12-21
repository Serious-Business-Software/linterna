//! The canvas renderer (platform ports contract, PP-3) beside the GPU's: polygons and strokes in both spaces.

mod support;

use fixed::Fx;
use game::{DrawItem, Rgba, Space, StrokeRing};
use support::{at, list, plain, v};

const TEAL: Rgba = Rgba::new(20, 180, 160, 140);

fn polygon(x: i32, y: i32) -> DrawItem {
    DrawItem::Polygon {
        origin: at(x, y),
        points: vec![v(-40, -40), v(50, -30), v(0, 60)],
        indices: vec![0, 1, 2],
        color: Rgba::new(200, 60, 200, 200),
        layer: 0,
    }
}

fn stroke(x: i32, y: i32) -> DrawItem {
    let points = vec![v(-60, -60), v(60, -60), v(40, 50)];
    let rings = vec![StrokeRing {
        points,
        closed: true,
    }];
    DrawItem::Polyline {
        origin: at(x, y),
        rings,
        width: Fx::from_int(6),
        color: TEAL,
        layer: 1,
    }
}

#[test]
fn polygons_and_strokes_match_in_the_world() {
    let d = plain(&list(Space::World, vec![stroke(-20, 0), polygon(20, 0)]));
    assert!(d.within_4 >= 0.999, "{d:?}");
}

#[test]
fn polygons_and_strokes_match_on_the_screen() {
    let d = plain(&list(
        Space::Screen,
        vec![stroke(640, 360), polygon(700, 200)],
    ));
    assert!(d.within_4 >= 0.999, "{d:?}");
}
