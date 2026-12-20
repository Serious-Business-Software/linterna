struct Uniforms {
    // Clip units per world unit on each axis, then the smallest quad half size in world units.
    scale: vec2<f32>,
    min_half: vec2<f32>,
    // Linear colours multiplied into a sprite; entry n is `game::Color` n.
    palette: array<vec4<f32>, 16>,
    // The screen pass's size in pixels, and 1 in `z` when snapped screen items round to it.
    grid: vec4<f32>,
};

// How far past a tie a snapped edge or texel sample is pushed, in pixels and texels: well above any GPU's rounding
// error, so a corner exactly on a pixel centre, or a sample exactly between texels, goes the same way everywhere.
const TIE: f32 = 0.015625;
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var pages: texture_2d_array<f32>;
@group(0) @binding(2) var samp: sampler;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) page: u32,
    @location(2) @interpolate(flat) tint: u32,
    // The quad corner from -1 to 1 on each axis, for an ellipse fill's edge.
    @location(3) local: vec2<f32>,
    // 0 for an atlas sprite or glyph, 1 for a rectangle fill, 2 for an ellipse fill.
    @location(4) @interpolate(flat) fill: u32,
    // A fill's colour, or a sprite's or glyph's custom tint (0 for its palette tint), as `Rgba::packed`.
    @location(5) @interpolate(flat) rgba: u32,
    // A sprite's flash as `Rgba::packed`, 0 for none: its alpha is how far the colour moves to the flash's.
    @location(6) @interpolate(flat) flash: u32,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32, @location(0) ipos: vec2<f32>, @location(1) half: vec2<f32>, @location(2) rect: vec2<u32>, @location(3) packed: u32, @location(4) color: u32, @location(5) flash: u32) -> VOut {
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
    var p = (ipos + corner * half_size) * u.scale;
    var texel = xy + t * wh;
    if (((packed >> 19u) & 1u) == 1u && u.grid.z > 0.0) {
        // A snapped screen item: each corner moves to the pixel edge that covers the same pixel centres (a
        // corner on a centre covers it, as the top-left rule does), and samples lean off texel boundaries.
        let px = vec2(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5) * u.grid.xy;
        let edge = ceil(px - vec2(0.5 + TIE)) / u.grid.xy;
        p = vec2(edge.x * 2.0 - 1.0, 1.0 - edge.y * 2.0);
        texel = texel + vec2(TIE);
    }
    o.pos = vec4(p, 0.0, 1.0);
    o.uv = texel / vec2<f32>(textureDimensions(pages));
    // A glyph samples its font's glyph page: the chain's slot `n` (in the low byte) is layer `layers - 1 - n`.
    o.page = select(packed & 0xffu, textureNumLayers(pages) - 1u - (packed & 0xffu), ((packed >> 17u) & 1u) == 1u);
    o.tint = (packed >> 8u) & 0xffu;
    o.local = corner;
    // A fill carries its colour in `rect.x` and its shape in `rect.y`.
    let fill = ((packed >> 18u) & 1u) == 1u;
    o.fill = select(0u, 1u + min(rect.y, 1u), fill);
    o.rgba = select(color, rect.x, fill);
    o.flash = flash;
    return o;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

// `r | g << 8 | b << 16 | a << 24` as 0 to 1, unpacked by hand (the portable profile denies `unpack4x8unorm`).
fn unpack_rgba(x: u32) -> vec4<f32> {
    return vec4<f32>(vec4<u32>(x & 0xffu, (x >> 8u) & 0xffu, (x >> 16u) & 0xffu, x >> 24u)) / 255.0;
}

// A tinted linear colour `rgb` moved toward the flash `x` (`Rgba::packed`) by its alpha, in linear light.
fn flashed(rgb: vec3<f32>, x: u32) -> vec3<f32> {
    if (x == 0u) {
        return rgb;
    }
    let f = unpack_rgba(x);
    return mix(rgb, srgb_to_linear(f.rgb), f.a);
}

// Premultiplies in linear space; the pipeline blends with `One, OneMinusSrcAlpha`.
@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    let c = textureSample(pages, samp, i.uv, i.page);
    let d = length(i.local);
    let edge = clamp((1.0 - d) / max(fwidth(d), 0.0001), 0.0, 1.0);
    if (i.fill != 0u) {
        let f = unpack4x8unorm(i.rgba);
        let a = f.a * select(1.0, edge, i.fill == 2u);
        return vec4(srgb_to_linear(f.rgb) * a, a);
    }
    if (i.rgba != 0u) {
        // A custom tint (CL contract rule 6): linear, with its alpha multiplying coverage.
        let t = unpack_rgba(i.rgba);
        let a = c.a * t.a;
        return vec4(flashed(c.rgb * srgb_to_linear(t.rgb), i.flash) * a, a);
    }
    return vec4(flashed(c.rgb * u.palette[i.tint & 15u].rgb, i.flash) * c.a, c.a);
}
