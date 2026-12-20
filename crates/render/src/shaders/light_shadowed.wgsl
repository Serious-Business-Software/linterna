// Shadowed radial light: same falloff as light.wgsl, attenuated by the per-light R8Unorm shadow mask.
struct Uniforms {
    scale: vec2<f32>,
    min_half: vec2<f32>,
    palette: array<vec4<f32>, 16>,
};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(1) @binding(0) var shadow_mask: texture_2d<f32>;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) rgb: vec3<f32>,
};

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

@vertex
fn vs(@builtin(vertex_index) vi: u32, @location(0) ipos: vec2<f32>, @location(1) radius: f32, @location(2) packed: u32, @location(3) color: u32) -> VOut {
    var c = array<vec2<f32>, 6>(
        vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0),
        vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0));
    let corner = c[vi];
    var o: VOut;
    o.pos = vec4((ipos + corner * radius) * u.scale, 0.0, 1.0);
    o.at = corner;
    let level = f32((packed >> 8u) & 0xffu) / 255.0;
    o.rgb = u.palette[packed & 15u].rgb * level;
    if (color != 0u) {
        // A custom colour (CL contract rule 5): its sRGB bytes in linear light, times its alpha.
        let rgb = vec3(f32(color & 0xffu), f32((color >> 8u) & 0xffu), f32((color >> 16u) & 0xffu)) / 255.0;
        o.rgb = srgb_to_linear(rgb) * (f32(color >> 24u) / 255.0) * level;
    }
    return o;
}

@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    let d2 = dot(i.at, i.at);
    if (d2 >= 1.0) { discard; }
    let shadow = textureLoad(shadow_mask, vec2<i32>(i.pos.xy), 0).r;
    let f = (1.0 - d2) * (1.0 - d2) * (1.0 - shadow);
    return vec4(i.rgb * f, 0.0);
}
