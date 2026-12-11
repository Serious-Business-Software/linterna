//! Shapes and maps contract, test 34: polygons and strokes draw through the mesh pipeline. Filled shapes
//! with holes, a concave shape, a translucent fill, closed and open strokes with bevel joins, a stroke
//! of several rings and a screen-space stroke match their goldens within 3 per channel. Holes show what
//! is below, and a translucent stroke blends once, so its joins are no darker than its segments.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{DrawItem, DrawList, Rgba, Space, StrokeRing, View};
use render::capture::Capturer;
use render::readback::RgbaImage;

/// One unit is one pixel, with the world origin at pixel (80, 45) and y up.
const SIZE: [u32; 2] = [160, 90];

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn origin() -> WorldPos {
    WorldPos::from_units(Fx::ZERO, Fx::ZERO)
}

fn polygon(points: Vec<Vec2Fx>, indices: Vec<u32>, color: Rgba) -> DrawItem {
    DrawItem::Polygon {
        origin: origin(),
        points,
        indices,
        color,
        layer: 0,
    }
}

fn stroke(rings: Vec<StrokeRing>, width: i32, color: Rgba) -> DrawItem {
    DrawItem::Polyline {
        origin: origin(),
        rings,
        width: Fx::from_int(width),
        color,
        layer: 1,
    }
}

fn ring(points: &[(i32, i32)], closed: bool) -> StrokeRing {
    StrokeRing {
        points: points.iter().map(|&(x, y)| v(x, y)).collect(),
        closed,
    }
}

/// A square with a square hole: the outer ring, then the hole, and two triangles per side between them.
fn holed_square() -> (Vec<Vec2Fx>, Vec<u32>) {
    let points = vec![
        v(-70, -35),
        v(-20, -35),
        v(-20, 15),
        v(-70, 15),
        v(-55, -20),
        v(-35, -20),
        v(-35, 0),
        v(-55, 0),
    ];
    let indices = (0..4)
        .flat_map(|i| {
            let j = (i + 1) % 4;
            [i, j, 4 + j, i, 4 + j, 4 + i]
        })
        .collect();
    (points, indices)
}

fn fills() -> DrawList {
    let mut list = DrawList::default();
    let (points, indices) = holed_square();
    list.push(1, false, polygon(points, indices, Rgba::rgb(230, 140, 40)));
    let l_shape = vec![
        v(0, -35),
        v(30, -35),
        v(30, -25),
        v(10, -25),
        v(10, 15),
        v(0, 15),
    ];
    let fan = vec![0, 1, 2, 0, 2, 3, 0, 3, 4, 0, 4, 5];
    list.push(2, false, polygon(l_shape, fan, Rgba::rgb(60, 200, 90)));
    let over = vec![v(20, -10), v(60, -10), v(40, 25)];
    list.push(
        3,
        false,
        polygon(over, vec![0, 1, 2], Rgba::new(40, 120, 230, 128)),
    );
    list
}

fn strokes() -> DrawList {
    let mut list = DrawList::default();
    let square = ring(&[(-60, -30), (-25, -30), (-25, 5), (-60, 5)], true);
    list.push(1, false, stroke(vec![square], 4, Rgba::rgb(60, 200, 90)));
    let zigzag = ring(&[(-10, -30), (10, 10), (30, -30), (50, 10)], false);
    list.push(
        2,
        false,
        stroke(vec![zigzag], 6, Rgba::new(255, 255, 255, 128)),
    );
    let holed = vec![
        ring(&[(55, -38), (75, -38), (75, -18), (55, -18)], true),
        ring(&[(60, -33), (70, -33), (70, -23), (60, -23)], true),
    ];
    list.push(3, false, stroke(holed, 2, Rgba::rgb(230, 140, 40)));
    let hud = ring(&[(40, 40), (400, 40), (400, 160)], false);
    let item = stroke(vec![hud], 24, Rgba::rgb(230, 60, 60));
    list.push_in(Space::Screen, 4, false, item);
    list
}

fn capture(list: &DrawList) -> RgbaImage {
    let view = View {
        center: origin(),
        half_height: Fx::from_int(45),
    };
    Capturer::new()
        .expect("gpu")
        .capture(list, &view, SIZE)
        .unwrap()
}

fn pixel(img: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * img.width + x) * 4) as usize;
    img.pixels[i..i + 4].try_into().unwrap()
}

fn near(a: [u8; 4], b: [u8; 4], within: u8) -> bool {
    (0..4).all(|i| a[i].abs_diff(b[i]) <= within)
}

fn matches_golden(image: &RgbaImage, name: &str) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let actual = root.join(format!("target/shapes-{name}-actual.png"));
    image.write_png(&actual).unwrap();
    let path = root.join(format!("golden/shapes/{name}.png"));
    let golden = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut reader = png::Decoder::new(golden.as_slice()).read_info().unwrap();
    let mut px = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut px).unwrap();
    assert_eq!([info.width, info.height], SIZE);
    let off = image
        .pixels
        .chunks(4)
        .zip(px.chunks(4))
        .filter(|(a, b)| (0..4).any(|i| a[i].abs_diff(b[i]) > 3))
        .count();
    assert_eq!(
        off,
        0,
        "{name}: pixels off by more than 3; see {}",
        actual.display()
    );
}

#[test]
fn shape_fills_and_strokes_match_goldens() {
    let image = capture(&fills());
    let background = pixel(&image, 150, 85);
    // The holed square's frame is filled, and its hole shows the background.
    assert!(near(pixel(&image, 18, 72), [230, 140, 40, 255], 2));
    assert_eq!(pixel(&image, 35, 55), background);
    // Inside the L's notch is empty; its bar is filled.
    assert_eq!(pixel(&image, 100, 40), background);
    assert!(near(pixel(&image, 84, 40), [60, 200, 90, 255], 2));
    matches_golden(&image, "fills");

    let image = capture(&strokes());
    let background = pixel(&image, 150, 85);
    // The closed square's edge is stroked and its inside is not.
    assert!(near(pixel(&image, 20, 75), [60, 200, 90, 255], 2));
    assert_eq!(pixel(&image, 37, 57), background);
    // The translucent zigzag blends once: the inside of its top join, where both segments' bodies
    // meet, is the same colour as the middle of a segment.
    let (join, middle) = (pixel(&image, 90, 39), pixel(&image, 80, 55));
    assert_ne!(middle, background);
    assert!(near(join, middle, 1), "join {join:?}, segment {middle:?}");
    // Both rings of the holed stroke are drawn, and between them is empty.
    assert!(near(pixel(&image, 154, 72), [230, 140, 40, 255], 2));
    assert!(near(pixel(&image, 149, 72), [230, 140, 40, 255], 2));
    assert_eq!(pixel(&image, 152, 72), background);
    matches_golden(&image, "strokes");
}
