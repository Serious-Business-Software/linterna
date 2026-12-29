struct View { first: vec2<f32>, last: vec2<f32>, mode: vec4<f32> }
@group(0) @binding(0) var hdr_tex: texture_2d<f32>;
@group(0) @binding(1) var<uniform> view: View;
@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u)) * 2.0 - 1.0, 0.0, 1.0);
}
fn agx_tonemap(col: vec3<f32>) -> vec3<f32> {
    let m = mat3x3<f32>(vec3(0.84247906, 0.04232824, 0.04237565), vec3(0.07843360, 0.87846864, 0.07843360), vec3(0.07922375, 0.07916613, 0.87914297));
    let inv = mat3x3<f32>(vec3(1.19687900, -0.05289685, -0.05297163), vec3(-0.09802088, 1.15190313, -0.09804345), vec3(-0.09902974, -0.09896118, 1.15107367));
    let x = clamp((log2(max(m * max(col, vec3(0.0)), vec3(1e-10))) + 12.47393) / 16.5, vec3(0.0), vec3(1.0));
    let x2 = x * x;
    let x4 = x2 * x2;
    let s = 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232;
    let v = pow(max(inv * s, vec3(0.0)), vec3(2.53));
    let l = dot(v, vec3(0.2126, 0.7152, 0.0722));
    return clamp(vec3(l) + 1.35 * (v - vec3(l)), vec3(0.0), vec3(1.0));
}
fn tonemap_rgb(x_in: vec3<f32>, mode: f32) -> vec3<f32> {
    let x = max(x_in, vec3(0.0));
    if (mode < 0.5) { return agx_tonemap(x); }
    if (mode < 1.5) { return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3(0.0), vec3(1.0)); }
    return clamp(x, vec3(0.0), vec3(1.0));
}
// Reads one pixel of this camera's own part of the picture, so split screen views never mix.
fn load_hdr(at: vec2<i32>) -> vec3<f32> {
    return max(textureLoad(hdr_tex, clamp(at, vec2<i32>(view.first), vec2<i32>(view.last)), 0).rgb, vec3<f32>(0.0));
}
// The part of a colour brighter than the screen can show, capped so one hot pixel leaves no dots around it.
fn bright_pass(at: vec2<i32>) -> vec3<f32> {
    let rgb = load_hdr(at);
    let peak = max(rgb.r, max(rgb.g, rgb.b));
    let soft = clamp(peak - 0.8, 0.0, 0.7);
    let over = max(peak - 1.15, soft * soft / 1.4);
    return rgb * (min(over, 6.0) / max(peak, 1e-4));
}
// Brightness on an even scale from 0 to 1, for finding edges.
fn luma_at(at: vec2<i32>) -> f32 {
    let l = dot(load_hdr(at), vec3<f32>(0.2126, 0.7152, 0.0722));
    return sqrt(l / (1.0 + l));
}
fn glow_at(ip: vec2<i32>) -> vec3<f32> {
    let e = vec2<i32>(1, 0);
    let s = vec2<i32>(0, 1);
    let near = bright_pass(ip + 2 * e) + bright_pass(ip - 2 * e) + bright_pass(ip + 2 * s) + bright_pass(ip - 2 * s);
    let diag = bright_pass(ip + 2 * e + 2 * s) + bright_pass(ip - 2 * e + 2 * s) + bright_pass(ip + 2 * e - 2 * s) + bright_pass(ip - 2 * e - 2 * s);
    let far = bright_pass(ip + 5 * e) + bright_pass(ip - 5 * e) + bright_pass(ip + 5 * s) + bright_pass(ip - 5 * s);
    return (bright_pass(ip) * 0.20 + near * 0.11 + diag * 0.06 + far * 0.03) * 0.24;
}
@fragment
fn fs_main(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let ip = vec2<i32>(p.xy);
    let c = textureLoad(hdr_tex, ip, 0);
    let mode = view.mode.x;
    if (mode >= 1.5) { return vec4<f32>(tonemap_rgb(c.rgb, mode), c.a); }
    var glow = vec3<f32>(0.0);
    if (view.mode.y < 0.5) { glow = glow_at(ip); }
    let here = tonemap_rgb(max(c.rgb, vec3<f32>(0.0)) + glow, mode);
    if (view.mode.z >= 0.5) { return vec4<f32>(here, c.a); }
    // Edge smoothing (FXAA): where brightness jumps, blend towards the neighbour across the edge.
    let e = vec2<i32>(1, 0);
    let s = vec2<i32>(0, 1);
    let lm = luma_at(ip);
    let ln = luma_at(ip - s);
    let ls = luma_at(ip + s);
    let le = luma_at(ip + e);
    let lw = luma_at(ip - e);
    let lmax = max(lm, max(max(ln, ls), max(le, lw)));
    let range = lmax - min(lm, min(min(ln, ls), min(le, lw)));
    if (range < max(0.06, lmax * 0.125)) { return vec4<f32>(here, c.a); }
    let lnw = luma_at(ip - s - e);
    let lne = luma_at(ip - s + e);
    let lsw = luma_at(ip + s - e);
    let lse = luma_at(ip + s + e);
    let edge_h = abs(lnw + lne - 2.0 * ln) + 2.0 * abs(lw + le - 2.0 * lm) + abs(lsw + lse - 2.0 * ls);
    let edge_v = abs(lnw + lsw - 2.0 * lw) + 2.0 * abs(ln + ls - 2.0 * lm) + abs(lne + lse - 2.0 * le);
    let mean = (2.0 * (ln + ls + le + lw) + lnw + lne + lsw + lse) / 12.0;
    let part = smoothstep(0.0, 1.0, abs(mean - lm) / max(range, 1e-4));
    let side = select(
        select(-e, e, abs(le - lm) >= abs(lw - lm)),
        select(-s, s, abs(ls - lm) >= abs(ln - lm)),
        edge_h >= edge_v,
    );
    let there = tonemap_rgb(load_hdr(ip + side) + glow, mode);
    return vec4<f32>(mix(here, there, part * part * 0.65), c.a);
}
