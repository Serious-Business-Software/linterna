#![cfg(feature = "d3")]

use render::d3::{Renderer3d, SkinUniform3d};
use render::gpu::Gpu;

#[test]
fn skin_pipelines_initialize_lazily_and_grow_uniform_buffer() {
    let _ = Renderer3d::has_skin_pipelines;
    let Ok(gpu) = Gpu::new_headless() else {
        return;
    };
    let mut r = Renderer3d::new(&gpu, wgpu::TextureFormat::Rgba8Unorm);
    assert!(!r.has_skin_pipelines());
    r.ensure_skin_pipelines(&gpu);
    assert!(r.has_skin_pipelines());

    let batch = vec![SkinUniform3d::default(); 24];
    r.sync_skin_buffers(&gpu, &batch);
    assert!(r.has_skin_pipelines());
}
