// ---- linterna material families ----
// The vertex stages of the item families a material draws, appended to a composed material module. They read the
// same instances as the plain pipelines, plus each instance's four parameters, and the renderer's camera block.
struct LnCamera {
    scale: vec2<f32>,
    min_half: vec2<f32>,
    palette: array<vec4<f32>, 16>,
    grid: vec4<f32>,
};
@group(2) @binding(0) var<uniform> ln_camera: LnCamera;

// As `atlas.wgsl`: how far past a tie a snapped corner or texel sample is pushed.
const ln_tie: f32 = 0.015625;

struct LnFamilyVary {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) source_uv: vec2<f32>,
    @location(2) tint: vec4<f32>,
    @location(3) custom: vec4<f32>,
    // The quad corner from -1 to 1 on each axis, for an ellipse fill's edge.
    @location(4) local: vec2<f32>,
    // 2 for an ellipse fill, else 0.
    @location(5) @interpolate(flat) shape: u32,
    // A sprite's flash (`r | g << 8 | b << 16 | a << 24`), 0 for none.
    @location(6) @interpolate(flat) flash: u32,
};

fn ln_corner(vi: u32) -> vec2<f32> {
    var c = array<vec2<f32>, 6>(
        vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0),
        vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0));
    return c[vi];
}

// `r | g << 8 | b << 16 | a << 24` as 0 to 1 (`unpack4x8unorm` is not in GLSL ES 3.00).
fn ln_unpack(x: u32) -> vec4<f32> {
    return vec4<f32>(vec4<u32>(x & 0xffu, (x >> 8u) & 0xffu, (x >> 16u) & 0xffu, x >> 24u)) / 255.0;
}

fn ln_srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

// Atlas sprites and fills (`AtlasInstance`), placed and snapped as `atlas.wgsl` places them.
@vertex
fn ln_atlas_vs(@builtin(vertex_index) vi: u32, @location(0) ipos: vec2<f32>, @location(1) half: vec2<f32>, @location(2) rect: vec2<u32>, @location(3) packed: u32, @location(5) custom: vec4<f32>, @location(6) color: u32, @location(7) flash: u32) -> LnFamilyVary {
    let corner = ln_corner(vi);
    var t = vec2(corner.x * 0.5 + 0.5, 0.5 - corner.y * 0.5);
    if (((packed >> 16u) & 1u) == 1u) { t.x = 1.0 - t.x; }
    let xy = vec2(f32(rect.x & 0xffffu), f32(rect.x >> 16u));
    let wh = vec2(f32(rect.y & 0xffffu), f32(rect.y >> 16u));
    var p = (ipos + corner * max(half, ln_camera.min_half)) * ln_camera.scale;
    var texel = xy + t * wh;
    if (((packed >> 19u) & 1u) == 1u && ln_camera.grid.z > 0.0) {
        let px = vec2(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5) * ln_camera.grid.xy;
        let edge = ceil(px - vec2(0.5 + ln_tie)) / ln_camera.grid.xy;
        p = vec2(edge.x * 2.0 - 1.0, 1.0 - edge.y * 2.0);
        texel = texel + vec2(ln_tie);
    }
    let fill = ((packed >> 18u) & 1u) == 1u;
    let f = ln_unpack(rect.x);
    var o: LnFamilyVary;
    o.pos = vec4(p, 0.0, 1.0);
    o.uv = t;
    o.source_uv = select(texel / vec2<f32>(textureDimensions(ln_source_tex)), t, fill);
    // A fill's colour, a custom tint (the instance's colour word, CL contract rule 6) or the palette tint, as
    // premultiplied linear.
    let k = ln_unpack(color);
    let custom_tint = vec4(ln_srgb_to_linear(k.rgb) * k.a, k.a);
    let tint = select(vec4(ln_camera.palette[(packed >> 8u) & 15u].rgb, 1.0), custom_tint, color != 0u);
    o.tint = select(tint, vec4(ln_srgb_to_linear(f.rgb) * f.a, f.a), fill);
    o.custom = custom;
    o.local = corner;
    o.shape = select(0u, 2u * min(rect.y, 1u), fill);
    o.flash = flash;
    return o;
}

@fragment
fn ln_family_fs(v: LnFamilyVary) -> @location(0) vec4<f32> {
    let d = length(v.local);
    let edge = clamp((1.0 - d) / max(fwidth(d), 0.0001), 0.0, 1.0);
    var c = material(LnMaterialIn(v.uv, v.source_uv, v.tint, v.custom, v.pos.xy - ln_draw.xy));
    if (v.flash != 0u) {
        // As `atlas.wgsl`: toward the flash by its alpha, in linear light, keeping the material's own alpha.
        let f = ln_unpack(v.flash);
        c = vec4(mix(c.rgb, ln_srgb_to_linear(f.rgb) * c.a, f.a), c.a);
    }
    return c * select(1.0, edge, v.shape == 2u);
}

// A quad corner turned by the top 16 bits of a binary angle (65536 units per turn).
fn ln_turn(v: vec2<f32>, angle: u32) -> vec2<f32> {
    let a = f32(angle & 0xffffu) * 6.28318530718 / 65536.0;
    let cs = cos(a);
    let sn = sin(a);
    return vec2(v.x * cs - v.y * sn, v.x * sn + v.y * cs);
}

// Turned and scaled atlas sprites (`AtlasInstance` with the transformed packing), as `atlas_transform.wgsl`.
@vertex
fn ln_transformed_vs(@builtin(vertex_index) vi: u32, @location(0) ipos: vec2<f32>, @location(1) half: vec2<f32>, @location(2) rect: vec2<u32>, @location(3) packed: u32, @location(5) custom: vec4<f32>, @location(6) color: u32, @location(7) flash: u32) -> LnFamilyVary {
    let corner = ln_corner(vi);
    var t = vec2(corner.x * 0.5 + 0.5, 0.5 - corner.y * 0.5);
    if (((packed >> 12u) & 1u) == 1u) { t.x = 1.0 - t.x; }
    if (((packed >> 13u) & 1u) == 1u) { t.y = 1.0 - t.y; }
    let xy = vec2(f32(rect.x & 0xffffu), f32(rect.x >> 16u));
    let wh = vec2(f32(rect.y & 0xffffu), f32(rect.y >> 16u));
    let local = ln_turn(corner * max(half, ln_camera.min_half), packed >> 16u);
    var o: LnFamilyVary;
    o.pos = vec4((ipos + local) * ln_camera.scale, 0.0, 1.0);
    o.uv = t;
    o.source_uv = (xy + t * wh) / vec2<f32>(textureDimensions(ln_source_tex));
    let k = ln_unpack(color);
    o.tint = select(vec4(ln_camera.palette[(packed >> 8u) & 0xfu].rgb, 1.0), vec4(ln_srgb_to_linear(k.rgb) * k.a, k.a), color != 0u);
    o.custom = custom;
    o.local = corner;
    o.shape = 0u;
    o.flash = flash;
    return o;
}

// Render targets drawn like sprites (`TargetInstance`), as `target.wgsl`: the source rectangle clamped to the
// target, the flips in the low bits, the tint straight sRGB bytes made premultiplied linear.
@vertex
fn ln_target_vs(@builtin(vertex_index) vi: u32, @location(0) ipos: vec2<f32>, @location(1) half: vec2<f32>, @location(2) source: vec4<f32>, @location(3) packed: u32, @location(4) tint: u32, @location(5) custom: vec4<f32>) -> LnFamilyVary {
    let corner = ln_corner(vi);
    var t = vec2(corner.x * 0.5 + 0.5, 0.5 - corner.y * 0.5);
    if ((packed & 1u) == 1u) { t.x = 1.0 - t.x; }
    if ((packed & 2u) == 2u) { t.y = 1.0 - t.y; }
    let dims = vec2<f32>(textureDimensions(ln_source_tex));
    let lo = min(source.xy, dims);
    let hi = clamp(source.zw, lo, dims);
    let s = ln_unpack(tint);
    let local = ln_turn(corner * max(half, ln_camera.min_half), packed >> 16u);
    var o: LnFamilyVary;
    o.pos = vec4((ipos + local) * ln_camera.scale, 0.0, 1.0);
    o.uv = t;
    o.source_uv = (lo + t * (hi - lo)) / dims;
    o.tint = vec4(ln_srgb_to_linear(s.rgb) * s.a, s.a);
    o.custom = custom;
    o.local = corner;
    o.shape = 0u;
    o.flash = 0u;
    return o;
}
