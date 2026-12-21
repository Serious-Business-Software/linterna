//! Draws one list on the software canvas and with wgpu, and says how the two pictures differ.
#![allow(dead_code)]

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::RenderPlan;
use game::{
    Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, ScreenSetup, Space, SpriteId, View,
};
use port::soft::SoftCanvas;
use port::{CanvasRenderer, Renderer, ScreenInfo};
use render::capture::Capturer;
use render::compare::{Diff, diff};
use render::compose::GameFrame;
use render::readback::RgbaImage;

pub static ATLAS: Atlas = Atlas {
    pages: &[
        include_bytes!("../data/sprite-atlas.png"),
        include_bytes!("../data/transform-atlas.png"),
    ],
    rects: &[AtlasRect::new(0, 1, 1, 6, 6), AtlasRect::new(1, 0, 0, 8, 8)],
    sprites: &[
        AtlasSprite::new("box", 0, 1),
        AtlasSprite::new("split", 1, 1),
    ],
};
pub const BOX: SpriteId = SpriteId::new(&ATLAS, 0);
pub const SPLIT: SpriteId = SpriteId::new(&ATLAS, 1);
pub const SIZE: [u32; 2] = [640, 360];

pub fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

pub fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

pub fn view() -> View {
    View {
        center: at(0, 0),
        half_height: Fx::from_int(90),
    }
}

pub fn list(space: Space, items: Vec<DrawItem>) -> DrawList {
    let mut list = DrawList::default();
    for (i, item) in items.into_iter().enumerate() {
        list.push_in(space, i as u32 + 1, space == Space::Screen, item);
    }
    list
}

/// Draws `frame` on a canvas and with wgpu, on the screen `setup`: the two pictures and what the canvas drew more
/// simply.
pub fn pictures(frame: &GameFrame, setup: ScreenSetup) -> ([RgbaImage; 2], Vec<String>) {
    let mut gpu = Capturer::new().unwrap();
    gpu.set_screen(setup);
    let (want, _) = gpu.capture_frame(frame, SIZE).unwrap();
    let mut soft = CanvasRenderer::new(SoftCanvas::new());
    let mut screen = ScreenInfo::new(SIZE);
    screen.setup = setup;
    soft.resize(screen);
    let report = soft.draw(frame).unwrap().unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    // A screen shows no alpha, which a see-through camera clear leaves in the GPU's picture.
    let opaque = |mut image: RgbaImage| {
        let alpha = image.pixels.iter_mut().skip(3).step_by(4);
        alpha.for_each(|a| *a = 255);
        image
    };
    let pictures = [soft.read().unwrap(), want].map(opaque);
    (pictures, report.fallbacks)
}

/// How the pictures of `list` drawn both ways in daylight differ. Nothing in it may need a simpler look.
pub fn both(list: &DrawList, plan: &RenderPlan, setup: ScreenSetup) -> Diff {
    let frame = GameFrame::still(list, plan, view(), Some(Color::Dim), 255, 0, 60);
    let ([got, want], fallbacks) = pictures(&frame, setup);
    assert_eq!(fallbacks, Vec::<String>::new());
    diff(&got, &want).unwrap()
}

/// `both` with the plain plan on the landscape screen.
pub fn plain(list: &DrawList) -> Diff {
    both(list, &RenderPlan::default(), ScreenSetup::default())
}
