// Textured meshes (`render::mesh_textured`): one vertex per triangle corner, already placed relative to the camera
// in units, sampling the atlas array at a texel position on one page, tinted by sRGB bytes with straight alpha.
struct Uniforms {
    // Clip units per world unit on each axis, then the smallest quad half size in world units.
    scale: vec2<f32>,
    min_half: vec2<f32>,
    palette: array<vec4<f32>, 16>,
    grid: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var pages: texture_2d_array<f32>;
@group(0) @binding(2) var samp: sampler;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) page: u32,
    @location(2) @interpolate(flat) rgba: u32,
};

@vertex
fn vs(@location(0) pos: vec2<f32>, @location(1) texel: vec2<f32>, @location(2) page: u32, @location(3) rgba: u32) -> VOut {
    var o: VOut;
    o.pos = vec4(pos * u.scale, 0.0, 1.0);
    o.uv = texel / vec2<f32>(textureDimensions(pages));
    o.page = page;
    o.rgba = rgba;
    return o;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

// Premultiplies in linear space, as sprites do; the pipeline blends with `One, OneMinusSrcAlpha`.
@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    let c = textureSample(pages, samp, i.uv, i.page);
    let t = unpack4x8unorm(i.rgba);
    let a = c.a * t.a;
    return vec4(c.rgb * srgb_to_linear(t.rgb) * a, a);
}
