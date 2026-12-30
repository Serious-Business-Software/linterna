//! The shader for clouds that take light and follow bones keeps to what WebGL2 has, and draws with the engine's layouts.

use assets3d::{
    SPLATS_IN_BLOCK, SplatBones3d, SplatExtras3d, SplatFacing3d, SplatShine3d, SplatSkin3d,
};
use render::d3::Renderer3d;
use render::d3::splat_gpu::SPLATS_3D_WGSL;
use render::d3::splat_live_gpu::{LiveSplatGpu, extra_texels, splats_live_wgsl};

#[test]
fn the_shader_runs_on_webgl2() {
    let text = splats_live_wgsl();
    let found = render::shader::portable_violations(text);
    assert!(found.is_empty(), "{found:?}");
    assert!(!text.contains("var<storage"));
    assert!(text.len() > SPLATS_3D_WGSL.len());
}

#[test]
fn its_pipelines_are_made_without_an_error() {
    let gpu = render::gpu::Gpu::new_headless().unwrap();
    let r = Renderer3d::new(&gpu, wgpu::TextureFormat::Rgba8Unorm);
    let errors = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let layouts = [&r.frame_layout, &r.draw_layout, &r.shadow_layout];
    let live = LiveSplatGpu::new(&gpu.device, layouts, splats_live_wgsl());
    live.picture(&gpu.device, r.hdr_format);
    live.shadow(&gpu.device);
    live.diagnostic(&gpu.device);
    let found = pollster::block_on(errors.pop());
    assert!(found.is_none(), "{found:?}");
}

#[test]
fn what_is_known_of_a_splat_is_at_its_place() {
    let facings: Vec<_> = (0..300)
        .map(|i| SplatFacing3d {
            around: [i as u8, 1],
            sure: 9,
        })
        .collect();
    let bones = |i: u32| SplatBones3d {
        joints: [i as u8, 0, 0, 0],
        weights: [i as u16, 0, 0],
    };
    let skin = SplatSkin3d {
        from_rest: vec![[[0; 4]; 3]; 256],
        splats: (0..300).map(bones).collect(),
    };
    let shine = |i: u32| SplatShine3d {
        rough: i as u8,
        metal: 7,
    };
    let mut extras = SplatExtras3d {
        facings,
        shines: (0..300).map(shine).collect(),
        skin: Some(skin),
    };
    let texels = extra_texels(&extras);
    assert_eq!(texels.len(), 512);
    let nothing = [0; 4];
    // A block starts with a texel that is no splat.
    assert_eq!([texels[0], texels[256], texels[302]], [nothing; 3]);
    assert_eq!(texels[255], [0x0009_01FE, 254, 254, 0x0001_07FE]);
    let second = SPLATS_IN_BLOCK + 2;
    assert_eq!(texels[second], [0x0009_01FF, 255, 255, 0x0001_07FF]);
    (extras.skin, extras.shines) = (None, Vec::new());
    assert_eq!(extra_texels(&extras)[2], [0x0009_0101, 0, 0, 0]);
}
