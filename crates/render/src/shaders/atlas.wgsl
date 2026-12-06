struct Uniforms {
    // Clip units per world unit on each axis, then the smallest quad half size in world units.
    scale: vec2<f32>,
    min_half: vec2<f32>,
    // Linear colours multiplied into a sprite; entry n is `game::Color` n.
    palette: array<vec4<f32>, 16>,
};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var pages: texture_2d_array<f32>;
@group(0) @binding(2) var samp: sampler;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) page: u32,
    @location(2) @interpolate(flat) tint: u32,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32, @location(0) ipos: vec2<f32>, @location(1) half: vec2<f32>, @location(2) rect: vec2<u32>, @location(3) packed: u32) -> VOut {
    var c = array<vec2<f32>, 6>(
        vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0),
        vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0));
    let corner = c[vi];
    let half_size = max(half, u.min_half);
    var t = vec2(corner.x * 0.5 + 0.5, 0.5 - corner.y * 0.5);
    if (((packed >> 16u) & 1u) == 1u) { t.x = 1.0 - t.x; }
    let xy = vec2(f32(rect.x & 0xffffu), f32(rect.x >> 16u));
    let wh = vec2(f32(rect.y & 0xffffu), f32(rect.y >> 16u));
    var o: VOut;
    o.pos = vec4((ipos + corner * half_size) * u.scale, 0.0, 1.0);
    o.uv = (xy + t * wh) / vec2<f32>(textureDimensions(pages));
    // A glyph samples the glyph page, always the last layer.
    o.page = select(packed & 0xffu, textureNumLayers(pages) - 1u, ((packed >> 17u) & 1u) == 1u);
    o.tint = (packed >> 8u) & 0xffu;
    return o;
}

// Premultiplies in linear space; the pipeline blends with `One, OneMinusSrcAlpha`.
@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    let c = textureSample(pages, samp, i.uv, i.page);
    return vec4(c.rgb * u.palette[i.tint & 15u].rgb * c.a, c.a);
}
