#![cfg(feature = "d3")]

use render::d3::{PBR_TEXTURED_WGSL, model_vertex_layout_3d};
use render::gpu::Gpu;

#[test]
fn pbr_textured_shader_is_portable_and_compiles_with_72_byte_vertex_layout() {
    assert_eq!(
        render::shader::portable_violations(PBR_TEXTURED_WGSL),
        Vec::<String>::new()
    );
    assert_eq!(model_vertex_layout_3d().array_stride, 72);

    let Ok(gpu) = Gpu::new_headless() else {
        return;
    };
    let _module = gpu
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("d3_pbr_textured_test"),
            source: wgpu::ShaderSource::Wgsl(PBR_TEXTURED_WGSL.into()),
        });
}
