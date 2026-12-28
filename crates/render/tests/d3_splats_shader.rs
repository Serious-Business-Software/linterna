//! The splat shader keeps to what WebGL2 has, and the largest cloud fits where its texture goes.

use assets3d::{MAX_SPLATS, SPLATS_IN_BLOCK, Splat3d, SplatBlock3d, SplatCloudAsset3d};
use render::d3::Renderer3d;
use render::d3::splat_gpu::{SPLATS_3D_WGSL, SplatGpu};

#[test]
fn the_shader_runs_on_webgl2() {
    let found = render::shader::portable_violations(SPLATS_3D_WGSL);
    assert!(found.is_empty(), "{found:?}");
    assert!(!SPLATS_3D_WGSL.contains("var<storage"));
}

#[test]
fn its_pipeline_and_the_largest_cloud_are_made_without_an_error() {
    let gpu = render::gpu::Gpu::new_headless().unwrap();
    let r = Renderer3d::new(&gpu, wgpu::TextureFormat::Rgba8Unorm);
    let errors = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let splats = SplatGpu::new(&gpu.device, &r.frame_layout, &r.draw_layout);
    splats.picture(&gpu.device, r.hdr_format);
    splats.upload(
        &gpu,
        &SplatCloudAsset3d {
            blocks: vec![SplatBlock3d::default(); MAX_SPLATS.div_ceil(SPLATS_IN_BLOCK)],
            splats: vec![Splat3d::default(); MAX_SPLATS],
        },
    );
    let found = pollster::block_on(errors.pop());
    assert!(found.is_none(), "{found:?}");
}
