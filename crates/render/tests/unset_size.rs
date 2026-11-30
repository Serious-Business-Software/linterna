use fixed::{Fx, WorldPos};
use render::gpu::Gpu;
use render::instance::SpriteInstance;
use render::pipeline::{CLEAR_COLOR, OFFSCREEN_FORMAT, SpriteRenderer};
use render::present::Camera;
use render::readback::Readback;

/// A renderer whose `target_size` was never set must not inflate sprites to cover the target.
#[test]
fn an_unset_target_size_draws_a_small_sprite_and_keeps_the_corner_clear() {
    let gpu = Gpu::new_headless().expect("gpu");
    let mut renderer = SpriteRenderer::new(&gpu, OFFSCREEN_FORMAT);
    let origin = WorldPos {
        chunk: [0, 0],
        local: [Fx::ZERO, Fx::ZERO],
    };
    let camera = Camera {
        center: origin,
        half_extent_units: [16.0, 16.0],
    };
    let size = [128u32, 128];
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: OFFSCREEN_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let tiny = SpriteInstance::new([0.0, 0.0], 0, 0, 0, 8);
    renderer.draw(&gpu, &mut encoder, &view, &camera, &[tiny], CLEAR_COLOR);
    let readback = Readback::new(&gpu, size);
    readback.encode_copy(&mut encoder, &texture);
    gpu.queue.submit([encoder.finish()]);
    let image = readback.finish(&gpu).unwrap();
    let corner = image.pixel(0, 0);
    assert_eq!(corner, image.pixel(127, 127));
    assert!(
        corner[0] < 80 && corner[1] < 80,
        "corner {corner:?} should be the clear colour"
    );
    assert!(
        image.pixel(64, 64)[0] > 150,
        "the sprite is drawn at the centre"
    );
}
