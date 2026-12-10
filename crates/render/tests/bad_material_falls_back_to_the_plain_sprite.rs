//! Conformance test 24 of the render contract: a material that fails the rules, fails to parse, or whose pipeline is
//! refused (the composer's test hook inside the error scope) draws exactly the plain pixels, with no panic and one
//! report each per frame; the engine's magenta error material appears in its place only while errors are shown, as
//! they are while a `ShaderWatch` is active (Fixed rule 10).

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{MaterialId, MaterialUse, RenderPlan, ShaderSource};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, Space, SpriteId, View};
use render::compose::{Composer, FrameReport, GameFrame};
use render::gpu::Gpu;
use render::pipeline::OFFSCREEN_FORMAT;
use render::readback::{Readback, RgbaImage};
use render::shader::ShaderState;

const SIZE: [u32; 2] = [320, 180];
const SHADERS: &[ShaderSource] = &[
    ShaderSource::material(
        "tinted",
        "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i) * vec4<f32>(0.2, 0.5, 1.0, 1.0);\n}\n",
    ),
    ShaderSource::material(
        "bound",
        "@group(2) @binding(0) var<uniform> x: f32;\nfn material(i: LnMaterialIn) -> vec4<f32> {\n    return vec4<f32>(x);\n}\n",
    ),
    ShaderSource::material(
        "garbled",
        "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i) +;\n}\n",
    ),
    ShaderSource::material(
        "refused",
        "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return vec4<f32>(1.0, 0.0, 0.0, 1.0);\n}\n",
    ),
];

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

fn square(x: i32, tint: Color) -> DrawItem {
    DrawItem::Sprite {
        center: WorldPos::from_units(Fx::from_int(x), Fx::ZERO),
        half: Vec2Fx::new(Fx::from_int(3), Fx::from_int(3)),
        sprite: white(),
        frame: 0,
        flip_x: false,
        tint,
        layer: 0,
    }
}

/// Plain squares at -10 and 10 around a square at 0 drawn with `material`, or plainly without one.
fn scene(material: Option<&'static str>) -> DrawList {
    let mut list = DrawList::default();
    list.push_in(Space::World, 0, false, square(-10, Color::Red));
    let middle = square(0, Color::White);
    match material {
        Some(name) => {
            let m = MaterialUse::new(MaterialId::new(name), [Fx::ZERO; 4]);
            list.push_material(Space::World, 1, false, middle, m);
        }
        None => list.push_in(Space::World, 1, false, middle),
    }
    list.push_in(Space::World, 2, false, square(10, Color::Green));
    list
}

fn draw(gpu: &Gpu, composer: &mut Composer, list: &DrawList) -> (RgbaImage, FrameReport) {
    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(9),
    };
    let plan = RenderPlan::default();
    let frame = GameFrame::still(list, &plan, view, Some(Color::Dim), 255, 30, 60);
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: SIZE[0],
            height: SIZE[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: OFFSCREEN_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let output = texture.create_view(&Default::default());
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let report = composer.draw(gpu, &mut encoder, &output, SIZE, &frame);
    let readback = Readback::new(gpu, SIZE);
    readback.encode_copy(&mut encoder, &texture);
    gpu.queue.submit([encoder.finish()]);
    (readback.finish(gpu).unwrap(), report)
}

fn pixel(image: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * image.width + x) * 4) as usize;
    image.pixels[i..i + 4].try_into().unwrap()
}

#[test]
fn failed_materials_draw_the_plain_pixels_and_report_once() {
    let gpu = Gpu::new_headless().expect("gpu");
    let mut composer = Composer::new(&gpu, OFFSCREEN_FORMAT, SHADERS, None);
    composer.force_pipeline_error(&gpu, "refused");
    let (plain, report) = draw(&gpu, &mut composer, &scene(None));
    assert!(report.fallbacks.is_empty(), "{:?}", report.fallbacks);
    let (good, report) = draw(&gpu, &mut composer, &scene(Some("tinted")));
    assert!(report.fallbacks.is_empty(), "{:?}", report.fallbacks);
    assert_ne!(good, plain, "a working material changes the frame");
    for (name, kind) in [
        ("bound", "rules"),
        ("garbled", "parse"),
        ("refused", "pipeline"),
    ] {
        for _ in 0..2 {
            let (image, report) = draw(&gpu, &mut composer, &scene(Some(name)));
            assert!(image == plain, "{name}: the plain pixels");
            assert_eq!(report.fallbacks.len(), 1, "{name}: {:?}", report.fallbacks);
            let text = &report.fallbacks[0];
            let named = text.starts_with(&format!("shaders/{name}.wgsl"));
            assert!(
                named && text.contains(&format!(": {kind}: ")),
                "{name}: {text}"
            );
        }
    }
    let status = composer.status();
    let refused = status.iter().find(|s| s.0 == "refused").unwrap();
    let ShaderState::FellBack(e) = &refused.1 else {
        panic!("{refused:?}")
    };
    assert!(e.to_string().contains(": pipeline: "), "{e}");
}

#[test]
fn the_error_material_shows_only_while_errors_are_shown() {
    let gpu = Gpu::new_headless().expect("gpu");
    let mut composer = Composer::new(&gpu, OFFSCREEN_FORMAT, SHADERS, None);
    let (plain, _) = draw(&gpu, &mut composer, &scene(None));
    composer.show_material_errors(true);
    let (shown, report) = draw(&gpu, &mut composer, &scene(Some("garbled")));
    assert_eq!(report.fallbacks.len(), 1, "{:?}", report.fallbacks);
    assert!(shown != plain, "the error material replaces the square");
    // The square covers 160 +- 30 by 90 +- 30; its checker cells are magenta and black, and the plain squares on
    // either side are unchanged.
    let colours: Vec<[u8; 4]> = (0..12)
        .map(|n| pixel(&shown, 132 + n * 5, 62 + n * 5))
        .collect();
    assert!(colours.contains(&[255, 0, 255, 255]), "{colours:?}");
    assert!(colours.contains(&[0, 0, 0, 255]), "{colours:?}");
    assert!(
        colours
            .iter()
            .all(|c| *c == [255, 0, 255, 255] || *c == [0, 0, 0, 255]),
        "{colours:?}"
    );
    for (x, y) in [(20, 90), (60, 90), (260, 90), (160, 10)] {
        assert_eq!(pixel(&shown, x, y), pixel(&plain, x, y), "{x}, {y}");
    }
    composer.show_material_errors(false);
    let (hidden, _) = draw(&gpu, &mut composer, &scene(Some("garbled")));
    assert!(hidden == plain, "plain again once errors are hidden");
}
