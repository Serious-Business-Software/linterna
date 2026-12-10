//! Found by the WebGL2 check (conformance test 35): wgpu's GL backend ignores a texture view's dimension, so a
//! material batch that viewed one layer of the atlas array as a 2D texture sampled an incomplete texture there
//! (opaque black) and drew every material sprite black. On GL the atlas layers are copied into 2D textures of their
//! own, which material batches sample instead; elsewhere they keep the one-layer views.

use game::render::{MaterialId, MaterialUse, ShaderSource};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, Fx, Space, View, WorldPos};
use render::atlas::copies_layers;
use render::compose::{Composer, GameFrame};
use render::gpu::Gpu;
use render::pipeline::OFFSCREEN_FORMAT;
use render::pool::slot;
use render::readback::{Readback, RgbaImage};

#[test]
fn only_gl_copies_atlas_layers() {
    assert!(copies_layers(wgpu::Backend::Gl));
    for backend in [
        wgpu::Backend::Metal,
        wgpu::Backend::Vulkan,
        wgpu::Backend::Dx12,
        wgpu::Backend::BrowserWebGpu,
        wgpu::Backend::Noop,
    ] {
        assert!(!copies_layers(backend), "{backend:?}");
    }
}

const SHADERS: &[ShaderSource] = &[ShaderSource::material(
    "same",
    "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i);\n}\n",
)];

fn white_atlas() -> &'static Atlas {
    let page = RgbaImage {
        width: 8,
        height: 8,
        pixels: [255; 4].repeat(64),
    };
    let png = page.png_bytes().expect("png");
    let bytes: &'static [u8] = Box::leak(png.into_boxed_slice());
    Box::leak(Box::new(Atlas {
        pages: Box::leak(vec![bytes].into_boxed_slice()),
        rects: Box::leak(vec![AtlasRect::new(0, 0, 0, 8, 8)].into_boxed_slice()),
        sprites: Box::leak(vec![AtlasSprite::new("white", 0, 1)].into_boxed_slice()),
    }))
}

/// A white sprite tinted green through a material that changes nothing: its centre pixel (the palette green is
/// about 70, 200, 90; an incomplete texture would make it black).
fn centre(gpu: &Gpu) -> [u8; 4] {
    let atlas = white_atlas();
    let mut list = DrawList::default();
    let item = DrawItem::Sprite {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half: fixed::Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
        sprite: atlas.sprite("white").expect("sprite"),
        frame: 0,
        flip_x: false,
        tint: Color::Green,
        layer: 1,
    };
    let m = MaterialUse::new(MaterialId::new("same"), [Fx::ZERO; 4]);
    list.push_material(Space::World, 1, false, item, m);
    let plan = game::render::RenderPlan::default();
    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(9),
    };
    let mut composer = Composer::new(gpu, OFFSCREEN_FORMAT, SHADERS, None);
    let frame = GameFrame::still(&list, &plan, view, Some(Color::Black), 255, 1, 60);
    let out = slot(gpu, [64, 36]);
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    composer.draw(gpu, &mut enc, &out.view, [64, 36], &frame);
    let readback = Readback::new(gpu, [64, 36]);
    readback.encode_copy(&mut enc, &out.texture);
    gpu.queue.submit([enc.finish()]);
    readback.finish(gpu).expect("readback").pixel(32, 18)
}

#[test]
fn a_material_sprite_samples_its_page_here() {
    let gpu = Gpu::new_headless().expect("gpu");
    let [r, g, b, a] = centre(&gpu);
    assert!(
        g > 150 && r < 120 && b < 120 && a == 255,
        "{:?}",
        [r, g, b, a]
    );
}

#[test]
fn a_material_sprite_samples_its_page_on_gl() {
    let Ok(gpu) = Gpu::new_gles() else {
        eprintln!("a_material_sprite_samples_its_page_on_gl: no GL adapter here, skipped");
        return;
    };
    let [r, g, b, a] = centre(&gpu);
    assert!(
        g > 150 && r < 120 && b < 120 && a == 255,
        "{:?}",
        [r, g, b, a]
    );
}
