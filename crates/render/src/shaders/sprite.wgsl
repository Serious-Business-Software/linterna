struct Uniforms {
    // Clip units per world unit on each axis, then the smallest quad half size in world units.
    scale: vec2<f32>,
    min_half: vec2<f32>,
    // Linear colours multiplied into a tinted sprite; entry n is `game::Color` n. Tint 0 keeps the sprite's own colours.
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
    let sprite = packed & 0xffu;
    let frame = (packed >> 8u) & 0xffu;
    var q4 = vec2(f32(packed >> 24u));
    if (extra != 0u) { q4 = vec2(f32(extra & 0xffffu), f32(extra >> 16u)); }
    let half_size = max(q4 / 16.0, u.min_half);
    var o: VOut;
    o.pos = vec4((ipos + corner * half_size) * u.scale, 0.0, 1.0);
    o.uv = vec2(corner.x * 0.5 + 0.5, 0.5 - corner.y * 0.5);
    o.layer = sprite * 4u + frame;
    o.tint = (packed >> 16u) & 0xffu;
    return o;
}

@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    let c = textureSample(sprites, samp, i.uv, i.layer);
    if (c.a < 0.5) { discard; }
    if (i.tint != 0u) { return vec4(c.rgb * u.palette[i.tint & 15u].rgb, c.a); }
    return c;
}
