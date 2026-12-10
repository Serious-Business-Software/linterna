//! Conformance test 22 of the render contract: a material that writes its inputs as colours (the item's own
//! parameters, the material's plan parameters, the frame block's time, tick and tick rate, `uv` across the item and
//! the pixel position in the drawn area) draws the expected quantized values within 1, and the same tick draws the
//! same pixels.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{
    CameraDesc, CameraId, MaterialId, MaterialUse, RenderPlan, ShaderSource, Viewport,
};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, Space, SpriteId, View};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [320, 180];

/// The input picked by `custom.w`, written as a colour over the sprite's coverage.
const INPUTS: ShaderSource = ShaderSource::material(
    "inputs",
    "fn material(i: LnMaterialIn) -> vec4<f32> {
    let s = ln_sprite(i);
    let k = u32(i.custom.w);
    var c = i.custom.xyz;
    if (k == 1u) {
        c = ln_param(2u).xyz;
    }
    if (k == 2u) {
        c = vec3<f32>(ln_frame.time / 20.0, f32(ln_frame.tick) / 1000.0, f32(ln_frame.tick_rate) / 100.0);
    }
    if (k == 3u) {
        c = vec3<f32>(i.uv, 0.5);
    }
    if (k == 4u) {
        c = vec3<f32>(i.frag_px / ln_frame.resolution, ln_frame.virtual_px);
    }
    return vec4<f32>(c * s.a, s.a);
}
",
);
const MATERIAL: MaterialId = MaterialId::new("inputs");

/// One white 8 by 8 sprite, in an atlas of its own made once (a frame draws sprites of one atlas).
fn white() -> SpriteId {
    static WHITE: std::sync::OnceLock<SpriteId> = std::sync::OnceLock::new();
    *WHITE.get_or_init(make_white)
}

fn make_white() -> SpriteId {
    let page = RgbaImage {
        width: 8,
        height: 8,
        pixels: [255; 4].repeat(64),
    };
    let bytes: &'static [u8] = Box::leak(page.png_bytes().unwrap().into_boxed_slice());
    let atlas: &'static Atlas = Box::leak(Box::new(Atlas {
        pages: Box::leak(vec![bytes].into_boxed_slice()),
        rects: Box::leak(vec![AtlasRect::new(0, 0, 0, 8, 8)].into_boxed_slice()),
        sprites: Box::leak(vec![AtlasSprite::new("white", 0, 1)].into_boxed_slice()),
    }));
    atlas.sprite("white").unwrap()
}

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

/// 10 pixels per unit, the origin at pixel 160, 90.
fn view() -> View {
    View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    }
}

/// A 40 by 40 pixel square centred `x`, `y` units from the origin, showing input `k` with `custom` in its x, y, z.
fn square(list: &mut DrawList, x: i32, y: i32, k: i32, custom: [Fx; 3]) {
    let item = DrawItem::Sprite {
        center: pos(x, y),
        half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(2)),
        sprite: white(),
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    };
    let params = [custom[0], custom[1], custom[2], Fx::from_int(k)];
    let id = list.items().len() as u32;
    list.push_material(
        Space::World,
        id,
        false,
        item,
        MaterialUse::new(MATERIAL, params),
    );
}

fn capture(capturer: &mut Capturer, list: &DrawList, plan: &RenderPlan, tick: u32) -> RgbaImage {
    let frame = GameFrame::still(list, plan, view(), Some(Color::Black), 255, tick, 60);
    let (image, report) = capturer.capture_frame(&frame, SIZE).expect("capture");
    assert!(
        report.warnings.is_empty() && report.fallbacks.is_empty(),
        "{report:?}"
    );
    image
}

/// The sRGB byte a linear value is stored as.
fn byte(v: f64) -> i32 {
    let s = if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as i32
}

fn pixel(image: &RgbaImage, x: u32, y: u32) -> [i32; 3] {
    let at = ((y * image.width + x) * 4) as usize;
    let p = &image.pixels[at..at + 3];
    [p[0], p[1], p[2]].map(i32::from)
}

fn near(image: &RgbaImage, x: u32, y: u32, want: [f64; 3]) {
    let got = pixel(image, x, y);
    let want = want.map(byte);
    let ok = got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 1);
    assert!(ok, "pixel {x}, {y}: {got:?}, expected {want:?}");
}

fn fx(v: f64) -> Fx {
    Fx((v * 65536.0).round() as i32)
}

fn scene() -> DrawList {
    let mut list = DrawList::default();
    let custom = [0.25, 0.5, 0.75].map(fx);
    square(&mut list, -10, 4, 0, custom);
    square(&mut list, -5, 4, 1, [Fx::ZERO; 3]);
    square(&mut list, 0, 4, 2, [Fx::ZERO; 3]);
    square(&mut list, 5, -4, 3, [Fx::ZERO; 3]);
    square(&mut list, 10, -4, 4, [Fx::ZERO; 3]);
    list
}

fn plan() -> RenderPlan {
    let mut plan = RenderPlan::default();
    let mut params = [[Fx::ZERO; 4]; 4];
    params[2] = [0.2, 0.4, 0.6, 0.0].map(fx);
    plan.material_params(MATERIAL, params, [None, None]);
    plan
}

#[test]
fn parameters_time_tick_uv_and_position_reach_the_material() {
    let mut capturer = Capturer::with_shaders(&[INPUTS], None).expect("gpu");
    let list = scene();
    let image = capture(&mut capturer, &list, &plan(), 600);
    // Square k covers pixels `centre - 20 .. centre + 20` on each axis.
    near(&image, 60, 50, [0.25, 0.5, 0.75]);
    near(&image, 110, 50, [0.2, 0.4, 0.6]);
    // Tick 600 at 60 ticks per second and fraction 1 is 10 seconds of drawn time.
    near(&image, 160, 50, [0.5, 0.6, 0.6]);
    for (px, py) in [(190, 110), (191, 123), (200, 130), (229, 149)] {
        let uv = [px - 190, py - 110].map(|n| (f64::from(n) + 0.5) / 40.0);
        near(&image, px, py, [uv[0], uv[1], 0.5]);
    }
    for (px, py) in [(240, 110), (255, 131), (279, 149)] {
        let at = [f64::from(px) + 0.5, f64::from(py) + 0.5];
        near(&image, px, py, [at[0] / 320.0, at[1] / 180.0, 0.25]);
    }
    // Outside the squares the background shows.
    assert_eq!(pixel(&image, 2, 2), [10, 10, 12]);
    let again = capture(&mut capturer, &list, &plan(), 600);
    assert_eq!(image, again, "the same tick draws the same pixels");
    let later = capture(&mut capturer, &list, &plan(), 900);
    near(&later, 160, 50, [0.75, 0.9, 0.6]);
}

#[test]
fn the_position_is_within_the_camera_rectangle() {
    let mut capturer = Capturer::with_shaders(&[INPUTS], None).expect("gpu");
    let mut list = DrawList::default();
    square(&mut list, 0, 0, 4, [Fx::ZERO; 3]);
    let mut plan = plan();
    let right = CameraDesc::new(view()).viewport(Viewport::RIGHT_HALF);
    plan.camera(CameraId(0), right);
    let image = capture(&mut capturer, &list, &plan, 600);
    // The right half is 160 by 180 and its camera keeps the 16:9 box: 5 pixels per unit around pixel 240, 90.
    for (px, py) in [(230, 80), (235, 95), (249, 99)] {
        let at = [f64::from(px - 160) + 0.5, f64::from(py) + 0.5];
        near(&image, px, py, [at[0] / 160.0, at[1] / 180.0, 0.25]);
    }
}
