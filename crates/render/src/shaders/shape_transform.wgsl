// Rotated and scaled shape quads. The packed word holds kind, palette tint, both flips and the top
// 16 bits of a u32 binary angle (65536 units per turn, so the low 16 bits are dropped); the extra
// word holds the scaled half size in Q4 units.
struct Uniforms {
    scale: vec2<f32>,
    min_half: vec2<f32>,
    palette: array<vec4<f32>, 16>,
};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var sprites: texture_2d_array<f32>;
@group(0) @binding(2) var samp: sampler;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) layer: u32,
    @location(2) @interpolate(flat) tint: u32,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32, @location(0) ipos: vec2<f32>, @location(1) packed: u32, @location(2) extra: u32) -> VOut {
    var c = array<vec2<f32>, 6>(
        vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0),
        vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0));
    let corner = c[vi];
    let kind = packed & 0xffu;
    let q4 = vec2(f32(extra & 0xffffu), f32(extra >> 16u));
    let half_size = max(q4 / 16.0, u.min_half);
    let angle = f32((packed >> 16u) & 0xffffu) * 6.28318530718 / 65536.0;
    let cs = cos(angle);
    let sn = sin(angle);
    let local = corner * half_size;
    let rotated = vec2(local.x * cs - local.y * sn, local.x * sn + local.y * cs);
    var t = vec2(corner.x * 0.5 + 0.5, 0.5 - corner.y * 0.5);
    if (((packed >> 12u) & 1u) == 1u) { t.x = 1.0 - t.x; }
    if (((packed >> 13u) & 1u) == 1u) { t.y = 1.0 - t.y; }
    var o: VOut;
    o.pos = vec4((ipos + rotated) * u.scale, 0.0, 1.0);
    o.uv = t;
    o.layer = kind * 4u;
    o.tint = (packed >> 8u) & 0xfu;
    return o;
}

@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    let c = textureSample(sprites, samp, i.uv, i.layer);
    if (c.a < 0.5) { discard; }
    if (i.tint != 0u) { return vec4(c.rgb * u.palette[i.tint & 15u].rgb, c.a); }
    return c;
}
