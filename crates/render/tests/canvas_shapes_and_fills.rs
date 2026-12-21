//! The canvas renderer (platform ports contract, PP-3) beside the GPU's: the generated shapes, in palette and custom
//! colours, and fills by layer. Only pixels on a turned or curved edge may fall the other way.

mod support;

use fixed::{Angle, Fx, Vec2Fx};
use game::{Color, DrawItem, FillShape, Rgba, Space};
use support::{at, list, plain, v};

const TEAL: Rgba = Rgba::new(20, 180, 160, 140);

#[test]
fn shapes() {
    let turn = Angle::from_degrees(30);
    let one = Vec2Fx::new(Fx::ONE, Fx::ONE);
    let mut items = Vec::new();
    for (row, color) in [(1, Color::Orange), (-1, Color::Rgba(TEAL))] {
        let y = row * 40;
        items.push(DrawItem::Rect {
            center: at(-110, y),
            half: v(20, 10),
            color,
        });
        items.push(DrawItem::Circle {
            center: at(-50, y),
            radius: Fx::from_int(17),
            color,
        });
        items.push(DrawItem::Number {
            pos: at(20, y),
            value: 9071,
            digit_height: Fx::from_int(24),
            color,
        });
        items.push(DrawItem::RectEx {
            center: at(110, y),
            half: v(20, 10),
            angle: turn,
            scale: one,
            color,
        });
    }
    let d = plain(&list(Space::World, items));
    assert!(d.within_4 >= 0.999, "{d:?}");
}

#[test]
fn fills_blend_in_layer_order() {
    let fill = |x, y, shape, color, layer| DrawItem::Fill {
        center: at(x, y),
        half: v(50, 30),
        shape,
        color,
        layer,
    };
    let d = plain(&list(
        Space::World,
        vec![
            fill(-70, 20, FillShape::Rect, TEAL, 2),
            fill(-40, 0, FillShape::Ellipse, Rgba::rgb(230, 90, 60), 1),
            fill(
                -90,
                -20,
                FillShape::Ellipse,
                Rgba::new(240, 240, 90, 100),
                3,
            ),
        ],
    ));
    // The rims of the ellipses fade over a slightly different width.
    assert!(d.within_4 >= 0.995, "{d:?}");
}
