//! The WebGL2 render check (render contract, conformance test 35): a frame with every built-in post pass, a custom
//! material and a custom pass, drawn by the web build in a browser without WebGPU. `render_check` reports, as one
//! line of JSON, where every shader stands once its error scope resolves, the fallbacks and console messages, the
//! frame's pixels, and the frame benchmark on WebGL2. The scene is shared with the native side, which compares.

use fixed::Vec2Fx;
use game::render::{MaterialId, MaterialUse, PostPass, PostStage, RenderPlan, ShaderSource};
use game::{
    Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, Fx, SpriteId, View, WorldPos,
};
use render::readback::RgbaImage;

/// The size of the checked frame.
pub const SIZE: [u32; 2] = [320, 180];
/// The id of the canvas the check page gives `render_check`.
pub const CANVAS_ID: &str = "render-check";

/// A hit-flash material and a five-tap blur pass, written as a game would.
pub const SHADERS: &[ShaderSource] = &[
    ShaderSource::material(
        "flash",
        "fn material(i: LnMaterialIn) -> vec4<f32> {\n    let s = ln_sprite(i);\n    return vec4<f32>(mix(s.rgb, vec3<f32>(s.a), i.custom.x), s.a);\n}\n",
    ),
    ShaderSource::post(
        "blur",
        "fn post(i: LnPostIn) -> vec4<f32> {\n    var c = vec4<f32>(0.0);\n    for (var k = -2; k <= 2; k++) {\n        c += ln_source(i.uv + vec2<f32>(f32(k), 0.0) * ln_frame.texel);\n    }\n    return c / 5.0;\n}\n",
    ),
];

/// One white 8 by 8 sprite, in an atlas of its own made once.
fn white() -> SpriteId {
    static WHITE: std::sync::OnceLock<SpriteId> = std::sync::OnceLock::new();
    *WHITE.get_or_init(|| {
        let page = RgbaImage {
            width: 8,
            height: 8,
            pixels: [255; 4].repeat(64),
        };
        let png = page.png_bytes().unwrap_or_default();
        let bytes: &'static [u8] = Box::leak(png.into_boxed_slice());
        let atlas: &'static Atlas = Box::leak(Box::new(Atlas {
            pages: Box::leak(vec![bytes].into_boxed_slice()),
            rects: Box::leak(vec![AtlasRect::new(0, 0, 0, 8, 8)].into_boxed_slice()),
            sprites: Box::leak(vec![AtlasSprite::new("white", 0, 1)].into_boxed_slice()),
        }));
        atlas.sprite("white").expect("the white sprite")
    })
}

fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

/// The game's view of the checked frame.
pub fn view() -> View {
    View {
        center: at(0, 0),
        half_height: Fx::from_int(9),
    }
}

/// Bright shapes and four tinted sprites, two of them flashed by the custom material.
pub fn scene() -> DrawList {
    let mut list = DrawList::default();
    let rects = [
        (-8, 4, Color::White),
        (6, -3, Color::Yellow),
        (0, 5, Color::Cyan),
    ];
    for (id, (x, y, color)) in (0..).zip(rects) {
        let half = Vec2Fx::new(Fx::from_int(2), Fx::ratio(3, 2));
        list.push(
            id,
            false,
            DrawItem::Rect {
                center: at(x, y),
                half,
                color,
            },
        );
    }
    let tints = [Color::Red, Color::Green, Color::Blue, Color::Purple];
    for (k, tint) in (0..4).zip(tints) {
        let item = DrawItem::Sprite {
            center: at(-9 + 6 * k, -5),
            half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(2)),
            sprite: white(),
            frame: 0,
            flip_x: false,
            tint,
            layer: 1,
        };
        let flash = [Fx::ratio(k, 4), Fx::ZERO, Fx::ZERO, Fx::ZERO];
        let m = MaterialUse::new(MaterialId::new("flash"), flash);
        list.push_material(game::Space::World, 10 + k as u32, false, item, m);
    }
    list
}

/// Every built-in post pass but the LUT on the World stage, and the custom blur on the Final stage.
pub fn plan() -> RenderPlan {
    let mut plan = RenderPlan::default();
    for pass in render::bench::every_builtin() {
        plan.post(PostStage::World, pass);
    }
    let blur = PostPass::Custom {
        shader: "blur",
        params: [[Fx::ZERO; 4]; 4],
        textures: [None; 2],
    };
    plan.post(PostStage::Final, blur);
    plan
}

/// The background of the checked frame.
pub const BACKGROUND: Color = Color::Dim;
/// The ambient light of the checked frame.
pub const AMBIENT: u8 = 230;

/// Lowercase hexadecimal of `bytes`, as the report carries pixels.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub mod lamps;

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(all(target_arch = "wasm32", feature = "d3"))]
pub use browser::lamps::lamp_check;
#[cfg(target_arch = "wasm32")]
pub use browser::render_check;
