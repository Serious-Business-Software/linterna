//! The shape index stays cheap for dense cities (SB-17): over a 100 by 100 grid of 4-unit
//! buildings 10 units apart, every 32-unit region, point and 64-unit ray box visits at most
//! `BOUND` index nodes, large shapes beside them still index normally, and every query answers
//! exactly what a scan of all shapes answers.

use std::sync::Arc;

use fixed::{Fx, Vec2Fx, WorldPos};
use world::WorldAabb;
use world::shapes::*;

/// The most index nodes one query box may visit on the dense grid; the 256-unit grid visited
/// about 650.
const BOUND: u64 = 96;

fn w(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Shape {
    let outer = vec![w(x0, y0), w(x1, y0), w(x1, y1), w(x0, y1)];
    let geometry = WorldGeometry::Filled {
        outer,
        holes: Vec::new(),
    };
    Shape::from_world(ShapeClass(1), ShapeFlags::SOLID, 0, geometry).unwrap()
}

#[test]
fn dense_grids_visit_few_index_nodes() {
    let mut shapes: Vec<(ShapeId, Shape)> = (0..10_000)
        .map(|i| {
            let (x, y) = ((i % 100) * 10, (i / 100) * 10);
            (ShapeId(1 + i as u32), rect(x, y, x + 4, y + 4))
        })
        .collect();
    // A park as large as a shape may be, under the grid, and a long block beside it.
    shapes.push((ShapeId(20_001), rect(-4096, -4096, 0, 0)));
    shapes.push((ShapeId(20_002), rect(-300, 0, -200, 1000)));
    let base = ShapeBase::new(shapes.clone()).unwrap();
    let mut layer = ShapeLayer::with_base(Arc::new(base));
    // An overlay building inside the grid and one large overlay shape.
    layer.insert(rect(5, 5, 9, 9)).unwrap();
    layer.insert(rect(1100, 0, 1500, 300)).unwrap();
    let all: Vec<(ShapeId, Shape)> = layer.iter().map(|(id, s)| (id, s.clone())).collect();
    let raw = Vec2Fx::new(Fx(1), Fx(1));
    let mut worst = 0;
    for i in 0..100 {
        let (x, y) = ((i % 10) * 100 - 20, (i / 10) * 100 - 20);
        let boxes = [
            WorldAabb::new(w(x, y), w(x + 32, y + 32)).unwrap(),
            WorldAabb::new(w(x + 2, y + 2), w(x + 2, y + 2).offset(raw)).unwrap(),
            WorldAabb::new(w(x, y + 1), w(x + 64, y + 1).offset(raw)).unwrap(),
        ];
        for area in boxes {
            let visits = layer.index_visits(area);
            worst = worst.max(visits);
            assert!(visits <= BOUND, "{area:?} visited {visits}");
            // Every shape is an axis-aligned rectangle, so touching the closed box is exactly
            // overlapping its bounds.
            let expected: Vec<ShapeId> = all
                .iter()
                .filter(|(_, s)| s.bounds().overlaps(&area))
                .map(|(id, _)| *id)
                .collect();
            assert_eq!(layer.region(area, &ShapeFilter::ALL).unwrap(), expected);
        }
    }
    println!("worst query box: {worst} index nodes");
    // Large shapes are still found, from far corners and across the whole grid.
    let corner = WorldAabb::new(w(-4000, -4000), w(-3990, -3990)).unwrap();
    assert_eq!(
        layer.region(corner, &ShapeFilter::ALL).unwrap(),
        [ShapeId(20_001)]
    );
    let across = WorldAabb::new(w(1200, 100), w(1210, 110)).unwrap();
    assert_eq!(layer.region(across, &ShapeFilter::ALL).unwrap().len(), 1);
    let block = WorldAabb::new(w(-250, 500), w(-240, 510)).unwrap();
    assert_eq!(
        layer.region(block, &ShapeFilter::ALL).unwrap(),
        [ShapeId(20_002)]
    );
}
