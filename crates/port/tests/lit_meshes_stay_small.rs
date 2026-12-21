//! A canvas lights a mesh by cutting its triangles, and a level can be one mesh of very many. How finely it cuts goes
//! by the size of those triangles, not of the whole mesh, or one small lamp would turn a level into millions.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::RenderPlan;
use game::{Color, DrawItem, DrawList, Rgba, View};
use port::{Canvas, CanvasRenderer, RenderError, Renderer, ScreenInfo, TextureId, Triangles};
use render_core::game_frame::GameFrame;
use render_core::image::RgbaImage;

/// A canvas that only counts the triangles it is given.
#[derive(Default)]
struct Counter(usize);

impl Canvas for Counter {
    fn resize(&mut self, _: [u32; 2]) {}
    fn texture(&mut self, _: TextureId, _: &RgbaImage) -> Result<(), RenderError> {
        Ok(())
    }
    fn begin(&mut self, _: Rgba) {
        self.0 = 0;
    }
    fn triangles(&mut self, batch: &Triangles) {
        self.0 += batch.vertices.len() / 3;
    }
    fn present(&mut self) -> Result<bool, RenderError> {
        Ok(true)
    }
}

fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

/// A square of `side` by `side` tiles, 8 units each, as one polygon.
fn ground(side: i32) -> DrawItem {
    let corner = |x: i32, y: i32| {
        let at = |v: i32| Fx::from_int((v - side / 2) * 8);
        Vec2Fx::new(at(x), at(y))
    };
    let points = (0..=side).flat_map(|y| (0..=side).map(move |x| corner(x, y)));
    let row = side as u32 + 1;
    let tile = |x: u32, y: u32| {
        let a = y * row + x;
        [a, a + 1, a + row, a + 1, a + row + 1, a + row]
    };
    let side = side as u32;
    DrawItem::Polygon {
        origin: at(0, 0),
        points: points.collect(),
        indices: (0..side)
            .flat_map(|y| (0..side).flat_map(move |x| tile(x, y)))
            .collect(),
        color: Rgba::rgb(90, 140, 60),
        layer: 0,
    }
}

#[test]
fn a_small_lamp_over_a_large_mesh_cuts_by_the_size_of_its_triangles() {
    let mut list = DrawList::default();
    list.push(1, false, ground(20));
    let lamp = DrawItem::Light {
        center: at(0, 0),
        radius: Fx::from_int(12),
        color: Color::White,
        intensity: 255,
    };
    list.push(2, false, lamp);
    let view = View {
        center: at(0, 0),
        half_height: Fx::from_int(90),
    };
    let plan = RenderPlan::default();
    let mut renderer = CanvasRenderer::new(Counter::default());
    renderer.resize(ScreenInfo::new([640, 360]));
    let frame = GameFrame::still(&list, &plan, view, None, 60, 0, 60);
    renderer.draw(&frame).unwrap();
    let drawn = renderer.canvas().0;
    // 800 triangles, each in 9 parts, and the floor behind them in at most 4,608.
    assert!((800..=800 * 9 + 4608).contains(&drawn), "{drawn} triangles");
}
