// The normal pass for atlas sprites, glyphs and fills (CL contract rules 13 and 14): each world item drawn with
// `BlendMode::Alpha` writes its world-space normal into the normal buffer, `((round(nx * 127) + 128) / 255,
// (round(ny * 127) + 128) / 255, mapped, coverage)`, blended over what is there by its coverage. A normal-mapped
// sprite reads its normal map's texel (re-encoded to the sRGB byte it was stored as), decodes it (128 is 0, green
// up), turns it by the item's flips and angle; everything else writes a flat normal with `mapped` 0. Portable: the
// glyph layer count comes from a uniform, not `textureNumLayers`, and bytes are unpacked by hand.
struct Uniforms {
    scale: vec2<f32>,
    min_half: vec2<f32>,
    palette: array<vec4<f32>, 16>,
    grid: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var pages: texture_2d_array<f32>;
@group(0) @binding(2) var samp: sampler;

// `x`: the number of layers in `pages`, so a glyph's slot `n` is layer `x - 1 - n`.
struct NormalPass {
    layers: vec4<u32>,
};
@group(1) @binding(0) var<uniform> np: NormalPass;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    // Where the colour pass samples, normalized.
    @location(0) uv: vec2<f32>,
    // The normal map texel under the fragment, in page pixels.
    @location(1) ntexel: vec2<f32>,
    @location(2) @interpolate(flat) page: u32,
    // The normal map's page in the low byte, `mapped` at bit 8, the fill shape (0 none, 1 rectangle, 2 ellipse) at
    // bits 9 and 10.
    @location(3) @interpolate(flat) nword: u32,
    // A fill's colour or a custom tint (`Rgba::packed`, 0 for a palette tint): its alpha scales coverage.
    @location(4) @interpolate(flat) rgba: u32,
    // The quad corner from -1 to 1, for an ellipse fill's edge.
    @location(5) local: vec2<f32>,
    // `flip_x | flip_y << 1`, and the top 16 bits of the binary angle.
    @location(6) @interpolate(flat) turn: u32,
};

fn corner_of(vi: u32) -> vec2<f32> {
    var c = array<vec2<f32>, 6>(
        vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0),
        vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0));
    return c[vi];
}

fn normal_word(nrm: vec4<u32>, fill: u32) -> u32 {
    return (nrm.z & 0xffu) | (min(nrm.w, 1u) << 8u) | (fill << 9u);
}

fn normal_texel(nrm: vec4<u32>, t: vec2<f32>) -> vec2<f32> {
    let xy = vec2(f32(nrm.x & 0xffffu), f32(nrm.x >> 16u));
    let wh = vec2(f32(nrm.y & 0xffffu), f32(nrm.y >> 16u));
    return xy + t * wh;
}

// Atlas sprites, glyphs and fills (`AtlasInstance`), placed as `atlas.wgsl` places world items.
@vertex
fn vs(@builtin(vertex_index) vi: u32, @location(0) ipos: vec2<f32>, @location(1) half: vec2<f32>, @location(2) rect: vec2<u32>, @location(3) packed: u32, @location(4) color: u32, @location(5) nrm: vec4<u32>) -> VOut {
    let corner = corner_of(vi);
    var t = vec2(corner.x * 0.5 + 0.5, 0.5 - corner.y * 0.5);
    let flip_x = (packed >> 16u) & 1u;
    if (flip_x == 1u) { t.x = 1.0 - t.x; }
    let xy = vec2(f32(rect.x & 0xffffu), f32(rect.x >> 16u));
    let wh = vec2(f32(rect.y & 0xffffu), f32(rect.y >> 16u));
    let is_fill = ((packed >> 18u) & 1u) == 1u;
    let glyph = ((packed >> 17u) & 1u) == 1u;
    var o: VOut;
    o.pos = vec4((ipos + corner * max(half, u.min_half)) * u.scale, 0.0, 1.0);
    o.uv = (xy + t * wh) / vec2<f32>(textureDimensions(pages));
    o.ntexel = normal_texel(nrm, t);
    o.page = select(packed & 0xffu, np.layers.x - 1u - (packed & 0xffu), glyph);
    o.nword = normal_word(nrm, select(0u, 1u + min(rect.y, 1u), is_fill));
    o.rgba = select(color, rect.x, is_fill);
    o.local = corner;
    o.turn = flip_x;
    return o;
}

// Turned and scaled atlas sprites (`AtlasInstance::transformed`), placed as `atlas_transform.wgsl` places them.
@vertex
fn vs_transformed(@builtin(vertex_index) vi: u32, @location(0) ipos: vec2<f32>, @location(1) half: vec2<f32>, @location(2) rect: vec2<u32>, @location(3) packed: u32, @location(4) color: u32, @location(5) nrm: vec4<u32>) -> VOut {
    let corner = corner_of(vi);
    let half_size = max(half, u.min_half);
    let angle = f32((packed >> 16u) & 0xffffu) * 6.28318530718 / 65536.0;
    let cs = cos(angle);
    let sn = sin(angle);
    let local = corner * half_size;
    let rotated = vec2(local.x * cs - local.y * sn, local.x * sn + local.y * cs);
    var t = vec2(corner.x * 0.5 + 0.5, 0.5 - corner.y * 0.5);
    if (((packed >> 12u) & 1u) == 1u) { t.x = 1.0 - t.x; }
    if (((packed >> 13u) & 1u) == 1u) { t.y = 1.0 - t.y; }
    let xy = vec2(f32(rect.x & 0xffffu), f32(rect.x >> 16u));
    let wh = vec2(f32(rect.y & 0xffffu), f32(rect.y >> 16u));
    var o: VOut;
    o.pos = vec4((ipos + rotated) * u.scale, 0.0, 1.0);
    o.uv = (xy + t * wh) / vec2<f32>(textureDimensions(pages));
    o.ntexel = normal_texel(nrm, t);
    o.page = packed & 0xffu;
    o.nword = normal_word(nrm, 0u);
    o.rgba = color;
    o.local = corner;
    o.turn = ((packed >> 12u) & 3u) | (packed & 0xffff0000u);
    return o;
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3(0.0031308));
}

@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    // Sampled and differentiated before any branch, so both stay in uniform control flow.
    let c = textureSample(pages, samp, i.uv, i.page);
    let d = length(i.local);
    let edge = clamp((1.0 - d) / max(fwidth(d), 0.0001), 0.0, 1.0);
    let fill = (i.nword >> 9u) & 3u;
    let alpha = f32(i.rgba >> 24u) / 255.0;
    var coverage = c.a * select(1.0, alpha, i.rgba != 0u);
    if (fill != 0u) {
        coverage = alpha * select(1.0, edge, fill == 2u);
    }
    var n = vec2(0.0, 0.0);
    var mapped = 0.0;
    if (((i.nword >> 8u) & 1u) == 1u) {
        let texel = textureLoad(pages, vec2<i32>(floor(i.ntexel)), i32(i.nword & 0xffu), 0);
        let bytes = round(linear_to_srgb(texel.rgb) * 255.0);
        var v = clamp((bytes - vec3(128.0)) / 127.0, vec3(-1.0), vec3(1.0));
        v = select(v, vec3(0.0), abs(v) < vec3(1.0 / 254.0));
        let len = length(v);
        var w = select(vec3(0.0, 0.0, 1.0), v / max(len, 0.000001), len > 0.0);
        if ((i.turn & 1u) == 1u) { w.x = -w.x; }
        if ((i.turn & 2u) == 2u) { w.y = -w.y; }
        let a = f32(i.turn >> 16u) * 6.28318530718 / 65536.0;
        let cs = cos(a);
        let sn = sin(a);
        n = vec2(w.x * cs - w.y * sn, w.x * sn + w.y * cs);
        mapped = 1.0;
    }
    let stored = (round(n * 127.0) + vec2(128.0)) / 255.0;
    return vec4(stored, mapped, coverage);
}
