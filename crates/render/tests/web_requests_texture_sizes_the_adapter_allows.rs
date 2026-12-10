//! Conformance test 31 of the render contract: the web build asks for the WebGL2 defaults raised to the adapter's
//! texture size, and a device that cannot render, blend and filter `Rgba16Float` draws its lights and post chains in
//! `Rgba8Unorm` instead.

use render::compose::{effect_format, float_renders};
use render::gpu::web_limits;
use render::plan::{BackendKind, DeviceCaps};
use wgpu::{
    TextureFormat, TextureFormatFeatureFlags as Flags, TextureFormatFeatures, TextureUsages,
};

#[test]
fn the_web_request_keeps_the_webgl2_defaults_but_takes_the_texture_size() {
    let offered = wgpu::Limits {
        max_texture_dimension_1d: 16384,
        max_texture_dimension_2d: 16384,
        max_texture_dimension_3d: 2048,
        max_bind_groups: 8,
        ..wgpu::Limits::downlevel_webgl2_defaults()
    };
    let asked = web_limits(&offered);
    let expected = wgpu::Limits {
        max_texture_dimension_1d: 16384,
        max_texture_dimension_2d: 16384,
        max_texture_dimension_3d: 2048,
        ..wgpu::Limits::downlevel_webgl2_defaults()
    };
    assert_eq!(asked, expected);
    assert!(
        asked.check_limits(&offered),
        "the request never asks for more than the adapter offers"
    );
    let small = wgpu::Limits::downlevel_webgl2_defaults();
    assert_eq!(web_limits(&small), small);
}

fn features(usages: TextureUsages, flags: Flags) -> TextureFormatFeatures {
    TextureFormatFeatures {
        allowed_usages: usages,
        flags,
    }
}

#[test]
fn half_floats_count_only_when_they_render_blend_and_filter() {
    let render = TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING;
    let all = Flags::FILTERABLE | Flags::BLENDABLE;
    assert!(float_renders(&features(render, all)));
    assert!(!float_renders(&features(
        TextureUsages::TEXTURE_BINDING,
        all
    )));
    assert!(!float_renders(&features(render, Flags::FILTERABLE)));
    assert!(!float_renders(&features(render, Flags::BLENDABLE)));
    assert!(!float_renders(&features(
        TextureUsages::empty(),
        Flags::empty()
    )));
}

#[test]
fn without_float_rendering_lights_and_bloom_take_8_bit() {
    let caps = |float_render| DeviceCaps {
        max_texture_side: 4096,
        float_render,
        backend: BackendKind::Gl,
    };
    assert_eq!(effect_format(&caps(true)), TextureFormat::Rgba16Float);
    assert_eq!(effect_format(&caps(false)), TextureFormat::Rgba8Unorm);
}
