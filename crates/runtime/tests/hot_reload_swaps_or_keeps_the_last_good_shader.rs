//! Conformance test 32 of the render contract: a `ShaderWatch` on a temporary folder replaces a shader with a valid
//! edit, rejects an invalid one while the previous version keeps drawing, and reverts to the embedded source when
//! the file is deleted (Fixed rule 15). A session stepped beside the watch keeps its ticks and hashes.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{MaterialId, MaterialUse, RenderPlan, ShaderSource};
use game::session::Session;
use game::{
    Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, Inputs, Space, SpriteId, View,
};
use render::compose::{Composer, GameFrame};
use render::gpu::Gpu;
use render::pipeline::OFFSCREEN_FORMAT;
use render::readback::{Readback, RgbaImage};
use render::shader::{ShaderErrorKind, ShaderSet, ShaderState};
use runtime::shader_watch::{ShaderEvent, ShaderWatch};
use std::path::PathBuf;

const EMBEDDED: &str = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i);\n}\n";
const RED: &str = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return vec4<f32>(1.0, 0.0, 0.0, 1.0) * ln_sprite(i).a;\n}\n";
const BROKEN: &str = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i) +;\n}\n";
const SHADERS: &[ShaderSource] = &[
    ShaderSource::material("flash", EMBEDDED),
    ShaderSource::post(
        "wave",
        "fn post(i: LnPostIn) -> vec4<f32> {\n    return ln_source(i.uv);\n}\n",
    ),
];
const SIZE: [u32; 2] = [160, 90];

/// A fresh, empty folder for one test.
fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn composed(set: &ShaderSet) -> String {
    set.shader("flash")
        .expect("flash is ready")
        .composed
        .clone()
}

#[test]
fn edits_replace_reject_and_revert() {
    let dir = folder("hot_reload_edits");
    let mut set = ShaderSet::new(SHADERS);
    let embedded = composed(&set);
    let mut watch = ShaderWatch::new(dir.clone(), SHADERS);
    assert_eq!(watch.poll(&mut set), vec![], "no files, nothing changes");

    // A file the same as the embedded source, and one for no registered shader, change nothing.
    std::fs::write(dir.join("flash.wgsl"), EMBEDDED).unwrap();
    std::fs::write(dir.join("other.wgsl"), RED).unwrap();
    assert_eq!(watch.poll(&mut set), vec![]);
    assert_eq!(set.generation(), 0);

    std::fs::write(dir.join("flash.wgsl"), RED).unwrap();
    assert_eq!(
        watch.poll(&mut set),
        vec![ShaderEvent::Replaced("flash".into())]
    );
    let red = composed(&set);
    assert!(red.contains("vec4<f32>(1.0, 0.0, 0.0, 1.0)"), "{red}");
    assert_eq!(set.generation(), 1);
    assert_eq!(
        watch.poll(&mut set),
        vec![],
        "an unchanged file is read once"
    );

    std::fs::write(dir.join("flash.wgsl"), BROKEN).unwrap();
    let events = watch.poll(&mut set);
    let [ShaderEvent::Rejected(e)] = events.as_slice() else {
        panic!("{events:?}")
    };
    assert_eq!(
        (e.shader.as_str(), e.kind),
        ("flash", ShaderErrorKind::Parse)
    );
    assert_eq!(e.line, Some(2), "{e}");
    assert_eq!(composed(&set), red, "the last good shader keeps running");
    assert_eq!(set.generation(), 1);
    assert_eq!(watch.poll(&mut set), vec![], "a rejection is reported once");

    std::fs::remove_file(dir.join("flash.wgsl")).unwrap();
    assert_eq!(
        watch.poll(&mut set),
        vec![ShaderEvent::Reverted("flash".into())]
    );
    assert_eq!(composed(&set), embedded);
    assert_eq!(watch.poll(&mut set), vec![]);
    let status = set.status();
    assert!(
        status.iter().all(|(_, s)| *s == ShaderState::Ready),
        "{status:?}"
    );
}

#[test]
fn a_material_file_cannot_replace_a_post_pass() {
    let dir = folder("hot_reload_kinds");
    let mut set = ShaderSet::new(SHADERS);
    let mut watch = ShaderWatch::new(dir.clone(), SHADERS);
    std::fs::write(dir.join("wave.wgsl"), RED).unwrap();
    let events = watch.poll(&mut set);
    let [ShaderEvent::Rejected(e)] = events.as_slice() else {
        panic!("{events:?}")
    };
    assert_eq!(e.shader, "wave");
    assert_eq!(set.generation(), 0);
}

#[test]
fn a_file_that_is_not_text_is_rejected_once() {
    let dir = folder("hot_reload_bytes");
    let mut set = ShaderSet::new(SHADERS);
    let mut watch = ShaderWatch::new(dir.clone(), SHADERS);
    std::fs::write(dir.join("flash.wgsl"), [0xff, 0xfe, 0x00]).unwrap();
    let events = watch.poll(&mut set);
    let [ShaderEvent::Rejected(e)] = events.as_slice() else {
        panic!("{events:?}")
    };
    assert_eq!(e.shader, "flash");
    assert_eq!(watch.poll(&mut set), vec![]);
    assert_eq!(set.generation(), 0);
}

#[test]
fn the_session_never_notices() {
    let dir = folder("hot_reload_session");
    let config = pong::PongConfig::default();
    let mut watched = Session::<pong::Pong>::new(config.clone(), 3, 60).unwrap();
    let mut plain = Session::<pong::Pong>::new(config, 3, 60).unwrap();
    let mut set = ShaderSet::new(SHADERS);
    let mut watch = ShaderWatch::new(dir.clone(), SHADERS);
    for (n, text) in [RED, BROKEN, EMBEDDED].into_iter().enumerate() {
        std::fs::write(dir.join("flash.wgsl"), text).unwrap();
        for _ in 0..10 {
            watched.step(&Inputs::default());
            watch.poll(&mut set);
            plain.step(&Inputs::default());
            assert_eq!(watched.tick_index(), plain.tick_index(), "edit {n}");
            assert_eq!(watched.hash(), plain.hash(), "edit {n}");
        }
    }
    std::fs::remove_file(dir.join("flash.wgsl")).unwrap();
    watch.poll(&mut set);
    assert_eq!(watched.record(), plain.record());
}

/// One white 8 by 8 sprite in an atlas of its own.
fn white() -> SpriteId {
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

fn draw(gpu: &Gpu, composer: &mut Composer, list: &DrawList) -> RgbaImage {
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
    assert!(report.fallbacks.is_empty(), "{:?}", report.fallbacks);
    let readback = Readback::new(gpu, SIZE);
    readback.encode_copy(&mut encoder, &texture);
    gpu.queue.submit([encoder.finish()]);
    readback.finish(gpu).unwrap()
}

fn centre(image: &RgbaImage) -> [u8; 4] {
    let i = ((SIZE[1] / 2 * image.width + SIZE[0] / 2) * 4) as usize;
    image.pixels[i..i + 4].try_into().unwrap()
}

#[test]
fn the_composer_draws_the_last_good_shader() {
    let dir = folder("hot_reload_draw");
    let gpu = Gpu::new_headless().expect("gpu");
    let mut composer = Composer::new(&gpu, OFFSCREEN_FORMAT, SHADERS, None);
    composer.show_material_errors(true);
    let mut watch = ShaderWatch::new(dir.clone(), SHADERS);
    let mut list = DrawList::default();
    let item = DrawItem::Sprite {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
        sprite: white(),
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    };
    let flash = MaterialUse::new(MaterialId::new("flash"), [Fx::ZERO; 4]);
    list.push_material(Space::World, 1, false, item, flash);

    let embedded = draw(&gpu, &mut composer, &list);
    assert_eq!(centre(&embedded), [255, 255, 255, 255]);

    std::fs::write(dir.join("flash.wgsl"), RED).unwrap();
    assert_eq!(watch.poll(composer.shaders_mut()).len(), 1);
    let red = draw(&gpu, &mut composer, &list);
    assert_eq!(centre(&red), [255, 0, 0, 255]);

    std::fs::write(dir.join("flash.wgsl"), BROKEN).unwrap();
    assert_eq!(watch.poll(composer.shaders_mut()).len(), 1);
    let kept = draw(&gpu, &mut composer, &list);
    assert!(kept == red, "an invalid edit keeps the red shader drawing");

    std::fs::remove_file(dir.join("flash.wgsl")).unwrap();
    assert_eq!(
        watch.poll(composer.shaders_mut()),
        vec![ShaderEvent::Reverted("flash".into())]
    );
    let reverted = draw(&gpu, &mut composer, &list);
    assert!(
        reverted == embedded,
        "a deletion draws the embedded shader again"
    );
}
