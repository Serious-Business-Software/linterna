// Polygons and strokes as plain triangles (`render::mesh`): one vertex per corner, already placed relative to the
// camera in units, with its colour packed as sRGB bytes and straight alpha.
struct Uniforms {
    // Clip units per world unit on each axis, then the smallest quad half size in world units.
    scale: vec2<f32>,
    min_half: vec2<f32>,
    palette: array<vec4<f32>, 16>,
    grid: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) rgba: u32,
};

@vertex
fn vs(@location(0) pos: vec2<f32>, @location(1) rgba: u32) -> VOut {
    var o: VOut;
    o.pos = vec4(pos * u.scale, 0.0, 1.0);
    o.rgba = rgba;
    return o;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

// Premultiplies in linear space; the pipeline blends with `One, OneMinusSrcAlpha`.
@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    let f = unpack4x8unorm(i.rgba);
    return vec4(srgb_to_linear(f.rgb) * f.a, f.a);
}
