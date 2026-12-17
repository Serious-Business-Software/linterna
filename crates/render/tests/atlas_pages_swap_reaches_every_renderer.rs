//! A composer whose output is not `OFFSCREEN_FORMAT` draws legacy frames with one renderer and planned frames with
//! another, made on the first planned frame. Atlas pages swapped while only one has drawn reach the other too, from
//! its first frame (QW2-6b), so turning a plan on after a reload never shows the old pages.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{Quality, RenderPlan};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, SpriteId, View};
use render::compose::{Composer, GameFrame};
use render::gpu::Gpu;
use render::readback::{Readback, RgbaImage};

const SIZE: [u32; 2] = [64, 64];
/// Not `OFFSCREEN_FORMAT`, so planned frames go through the composer's second renderer.
const OUTPUT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8UnormSrgb;
/// Green reads the same in BGRA and RGBA bytes.
const GREEN: [u8; 4] = [0, 255, 0, 255];

fn page(rgba: [u8; 4]) -> Vec<u8> {
    RgbaImage {
        width: 8,
        height: 8,
        pixels: rgba.repeat(64),
    }
    .png_bytes()
    .unwrap()
}

fn sprite() -> SpriteId {
    static SPRITE: std::sync::OnceLock<SpriteId> = std::sync::OnceLock::new();
    *SPRITE.get_or_init(|| {
        let bytes: &'static [u8] = Box::leak(page([255, 0, 0, 255]).into_boxed_slice());
        let atlas: &'static Atlas = Box::leak(Box::new(Atlas {
            pages: Box::leak(vec![bytes].into_boxed_slice()),
            rects: Box::leak(vec![AtlasRect::new(0, 0, 0, 8, 8)].into_boxed_slice()),
            sprites: Box::leak(vec![AtlasSprite::new("swap", 0, 1)].into_boxed_slice()),
        }));
        atlas.sprite("swap").unwrap()
    })
}

fn centre(gpu: &Gpu, composer: &mut Composer, plan: &RenderPlan) -> [u8; 4] {
    let mut list = DrawList::default();
    let item = DrawItem::Sprite {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
        sprite: sprite(),
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    };
    list.push(1, false, item);
    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(8),
    };
    let frame = GameFrame::still(&list, plan, view, None, 255, 0, 60);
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
        format: OUTPUT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let output = texture.create_view(&Default::default());
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    composer.draw(gpu, &mut encoder, &output, SIZE, &frame);
    let readback = Readback::new(gpu, SIZE);
    readback.encode_copy(&mut encoder, &texture);
    gpu.queue.submit([encoder.finish()]);
    let image = readback.finish(gpu).unwrap();
    let i = ((32 * image.width + 32) * 4) as usize;
    image.pixels[i..i + 4].try_into().unwrap()
}

#[test]
fn a_swap_reaches_the_renderer_made_after_it() {
    let gpu = Gpu::new_headless().expect("gpu");
    let mut composer = Composer::new(&gpu, OUTPUT, &[], None);
    let legacy = RenderPlan::default();
    let mut planned = RenderPlan::default();
    planned.quality(Quality::Full);
    assert_ne!(centre(&gpu, &mut composer, &legacy), GREEN, "red to start");

    composer.replace_atlas_pages(vec![page(GREEN)]).unwrap();
    assert_eq!(centre(&gpu, &mut composer, &legacy), GREEN);
    assert_eq!(
        centre(&gpu, &mut composer, &planned),
        GREEN,
        "the planned frame's renderer, made now, draws the swapped pages"
    );
    assert_eq!(centre(&gpu, &mut composer, &legacy), GREEN);
}
