// Render targets drawn like sprites. The target holds premultiplied linear colour; the source rectangle (target
// pixels) is clamped to it; packed holds the top 16 bits of the angle and flip_x | flip_y << 1 in its low bits;
// the tint is sRGB bytes with straight alpha and multiplies.
struct Uniforms {
    scale: vec2<f32>,
    min_half: vec2<f32>,
    palette: array<vec4<f32>, 16>,
};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var samp: sampler;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) tint: vec4<f32>,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32, @location(0) ipos: vec2<f32>, @location(1) half: vec2<f32>, @location(2) source: vec4<f32>, @location(3) packed: u32, @location(4) tint: u32) -> VOut {
    var c = array<vec2<f32>, 6>(
        vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0),
        vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0));
    let corner = c[vi];
    let local = corner * max(half, u.min_half);
    let angle = f32(packed >> 16u) * 6.28318530718 / 65536.0;
    let cs = cos(angle);
    let sn = sin(angle);
    let rotated = vec2(local.x * cs - local.y * sn, local.x * sn + local.y * cs);
    var t = vec2(corner.x * 0.5 + 0.5, 0.5 - corner.y * 0.5);
    if ((packed & 1u) == 1u) { t.x = 1.0 - t.x; }
    if ((packed & 2u) == 2u) { t.y = 1.0 - t.y; }
    let dims = vec2<f32>(textureDimensions(tex));
    let lo = min(source.xy, dims);
    let hi = clamp(source.zw, lo, dims);
    let s = unpack4x8unorm(tint);
    let lin = select(pow((s.rgb + 0.055) / 1.055, vec3(2.4)), s.rgb / 12.92, s.rgb <= vec3(0.04045));
    var o: VOut;
    o.pos = vec4((ipos + rotated) * u.scale, 0.0, 1.0);
    o.uv = (lo + t * (hi - lo)) / dims;
    o.tint = vec4(lin * s.a, s.a);
    return o;
}

@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    return textureSampleLevel(tex, samp, i.uv, 0.0) * i.tint;
}
