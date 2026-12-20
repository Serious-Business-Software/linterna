// The light buffer over normal-mapped items (CL contract rule 15): light.wgsl and light_shadowed.wgsl, each light's
// contribution times `mix(1, s, mapped)` read from the normal buffer at the fragment, where `s` is
// `clamp(dot(n, L) / h, 0, 2)` for the pixel's normal `n`, the offset `L` from the pixel to the light standing `h`
// (the light height times the radius) above it. Where `mapped` is 0 the factor is exactly 1.
struct Uniforms {
    scale: vec2<f32>,
    min_half: vec2<f32>,
    palette: array<vec4<f32>, 16>,
};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(1) @binding(0) var shadow_mask: texture_2d<f32>;
@group(2) @binding(0) var normals: texture_2d<f32>;
// `x`: the frame's light height, as a fraction of each light's radius.
@group(2) @binding(1) var<uniform> height: vec4<f32>;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    // Where the fragment is in the light's quad, -1 to 1 on each axis.
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) rgb: vec3<f32>,
    @location(2) @interpolate(flat) radius: f32,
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
    o.radius = radius;
    let level = f32((packed >> 8u) & 0xffu) / 255.0;
    o.rgb = u.palette[packed & 15u].rgb * level;
    if (color != 0u) {
        let rgb = vec3(f32(color & 0xffu), f32((color >> 8u) & 0xffu), f32((color >> 16u) & 0xffu)) / 255.0;
        o.rgb = srgb_to_linear(rgb) * (f32(color >> 24u) / 255.0) * level;
    }
    return o;
}

// The relief factor at this fragment: exactly 1 where nothing normal-mapped drew.
fn relief(i: VOut) -> f32 {
    let t = textureLoad(normals, vec2<i32>(i.pos.xy), 0);
    let n = (round(t.rg * 255.0) - vec2(128.0)) / 127.0;
    let nz = sqrt(max(0.0, 1.0 - dot(n, n)));
    let h = height.x * i.radius;
    let to_light = -i.at * i.radius;
    let s = clamp((dot(n, to_light) + nz * h) / h, 0.0, 2.0);
    return mix(1.0, s, t.b);
}

@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    let d2 = dot(i.at, i.at);
    if (d2 >= 1.0) { discard; }
    let f = (1.0 - d2) * (1.0 - d2);
    return vec4(i.rgb * (f * relief(i)), 0.0);
}

@fragment
fn fs_shadowed(i: VOut) -> @location(0) vec4<f32> {
    let d2 = dot(i.at, i.at);
    if (d2 >= 1.0) { discard; }
    let shadow = textureLoad(shadow_mask, vec2<i32>(i.pos.xy), 0).r;
    let f = (1.0 - d2) * (1.0 - d2) * (1.0 - shadow);
    return vec4(i.rgb * (f * relief(i)), 0.0);
}
