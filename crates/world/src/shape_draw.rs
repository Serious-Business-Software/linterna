//! Drawing the shape layer (shapes and maps contract, fixed rule 16): fills triangulated by
//! `geom::triangulate` and strokes, pure and repeatable, with draw IDs that follow the shape.

use crate::geometry::WorldAabb;
use crate::shapes::*;
use fixed::Fx;
use game::{DrawIds, DrawItem, DrawList, Rgba, StrokeRing};

/// How one shape draws: a fill (filled shapes only), a stroke of the given width, the layer, and
/// the first ID of the game's reserved block (`DrawIds::take(2 * (max_shape_id + 1))`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeStyle {
    pub fill: Option<Rgba>,
    pub stroke: Option<(Rgba, Fx)>,
    pub layer: i8,
    pub draw_base: u32,
}

/// Draws every shape touching `view` that `style` maps to a style, in ascending `ShapeId`, fill
/// then stroke, with draw IDs `draw_base + 2 * id` and `+ 1`. A filled shape's one stroke item
/// holds its outer ring and every hole, closed; a polyline strokes itself, closed or open. Nothing is drawn when an ID would reach
/// `DrawIds::KEYED` (`OutOfRange`).
pub fn draw_shapes(
    layer: &ShapeLayer,
    view: WorldAabb,
    style: &dyn Fn(ShapeId, &Shape) -> Option<ShapeStyle>,
    list: &mut DrawList,
) -> Result<(), ShapeError> {
    let mut items = Vec::new();
    for (id, shape) in layer.candidates(view.min, view.max) {
        if !shape.touches(view.min, view.max) {
            continue;
        }
        let Some(style) = style(id, shape) else {
            continue;
        };
        let fill_id =
            id.0.checked_mul(2)
                .and_then(|v| v.checked_add(style.draw_base))
                .filter(|&v| v < DrawIds::KEYED - 1)
                .ok_or(ShapeError::OutOfRange)?;
        let origin = shape.anchor;
        match &shape.geometry {
            ShapeGeometry::Filled { outer, holes } => {
                if let Some(color) = style.fill {
                    let holes: Vec<_> = holes.iter().map(|hole| hole.to_vec()).collect();
                    let mesh =
                        geom::triangulate(outer, &holes).map_err(|_| ShapeError::NotSimple)?;
                    let item = DrawItem::Polygon {
                        origin,
                        points: mesh.vertices,
                        indices: mesh.triangles.concat(),
                        color,
                        layer: style.layer,
                    };
                    items.push((fill_id, item));
                }
                if let Some((color, width)) = style.stroke {
                    let ring = |points: &[fixed::Vec2Fx]| StrokeRing {
                        points: points.to_vec(),
                        closed: true,
                    };
                    let rings = std::iter::once(&**outer).chain(holes.iter().map(|h| &**h));
                    let item = DrawItem::Polyline {
                        origin,
                        rings: rings.map(ring).collect(),
                        width,
                        color,
                        layer: style.layer,
                    };
                    items.push((fill_id + 1, item));
                }
            }
            ShapeGeometry::Polyline { points, closed, .. } => {
                if let Some((color, width)) = style.stroke {
                    let rings = vec![StrokeRing {
                        points: points.to_vec(),
                        closed: *closed,
                    }];
                    let item = DrawItem::Polyline {
                        origin,
                        rings,
                        width,
                        color,
                        layer: style.layer,
                    };
                    items.push((fill_id + 1, item));
                }
            }
        }
    }
    for (id, item) in items {
        list.push(id, false, item);
    }
    Ok(())
}
