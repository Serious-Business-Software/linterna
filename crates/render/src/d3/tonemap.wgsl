struct EnvUbo { skip: array<vec4<f32>, 36>, fog0: vec4<f32>, fog1: vec4<f32> }
@group(0) @binding(0) var hdr_tex: texture_2d<f32>;
@group(0) @binding(1) var<uniform> env: EnvUbo;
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
fn load_hdr(coord: vec2<i32>, max_c: vec2<i32>) -> vec4<f32> {
    return textureLoad(hdr_tex, clamp(coord, vec2<i32>(0, 0), max_c), 0);
}
fn bright_pass(rgb: vec3<f32>) -> vec3<f32> {
    let peak = max(rgb.r, max(rgb.g, rgb.b));
    let knee = 0.35;
    let soft = clamp(peak - 1.15 + knee, 0.0, 2.0 * knee);
    let contrib = max(peak - 1.15, (soft * soft) / (4.0 * knee + 1e-5));
    return rgb * (contrib / max(peak, 1e-4));
}
fn luma_ldr(rgb: vec3<f32>) -> f32 {
    return dot(rgb, vec3<f32>(0.299, 0.587, 0.114));
}
@fragment
fn fs_main(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(textureDimensions(hdr_tex, 0));
    let max_c = max(dims - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let ip = vec2<i32>(p.xy);
    let c = load_hdr(ip, max_c);
    let mode = env.fog1.z;
    if (mode >= 1.5) {
        return vec4<f32>(tonemap_rgb(c.rgb, mode), c.a);
    }
    // Soft selective HDR emissive bloom (12-tap dual-ring halo strictly above HDR 1.15).
    var bloom = bright_pass(c.rgb) * 0.20;
    bloom = bloom + (
        bright_pass(load_hdr(ip + vec2<i32>(2, 0), max_c).rgb)
        + bright_pass(load_hdr(ip + vec2<i32>(-2, 0), max_c).rgb)
        + bright_pass(load_hdr(ip + vec2<i32>(0, 2), max_c).rgb)
        + bright_pass(load_hdr(ip + vec2<i32>(0, -2), max_c).rgb)
    ) * 0.11;
    bloom = bloom + (
        bright_pass(load_hdr(ip + vec2<i32>(2, 2), max_c).rgb)
        + bright_pass(load_hdr(ip + vec2<i32>(-2, 2), max_c).rgb)
        + bright_pass(load_hdr(ip + vec2<i32>(2, -2), max_c).rgb)
        + bright_pass(load_hdr(ip + vec2<i32>(-2, -2), max_c).rgb)
    ) * 0.06;
    bloom = bloom + (
        bright_pass(load_hdr(ip + vec2<i32>(5, 0), max_c).rgb)
        + bright_pass(load_hdr(ip + vec2<i32>(-5, 0), max_c).rgb)
        + bright_pass(load_hdr(ip + vec2<i32>(0, 5), max_c).rgb)
        + bright_pass(load_hdr(ip + vec2<i32>(0, -5), max_c).rgb)
    ) * 0.03;

    // Luma-guided FXAA edge smoothing in display space over the 3x3 neighborhood.
    let tm_m = tonemap_rgb(c.rgb + bloom * 0.24, mode);
    let tm_n = tonemap_rgb(load_hdr(ip + vec2<i32>(0, -1), max_c).rgb, mode);
    let tm_s = tonemap_rgb(load_hdr(ip + vec2<i32>(0, 1), max_c).rgb, mode);
    let tm_e = tonemap_rgb(load_hdr(ip + vec2<i32>(1, 0), max_c).rgb, mode);
    let tm_w = tonemap_rgb(load_hdr(ip + vec2<i32>(-1, 0), max_c).rgb, mode);
    let lm = luma_ldr(tm_m);
    let ln = luma_ldr(tm_n);
    let ls = luma_ldr(tm_s);
    let le = luma_ldr(tm_e);
    let lw = luma_ldr(tm_w);
    let lmin = min(lm, min(min(ln, ls), min(le, lw)));
    let lmax = max(lm, max(max(ln, ls), max(le, lw)));
    let lrange = lmax - lmin;
    if (lrange < max(0.06, lmax * 0.125)) {
        return vec4<f32>(tm_m, c.a);
    }
    let lnw = luma_ldr(tonemap_rgb(load_hdr(ip + vec2<i32>(-1, -1), max_c).rgb, mode));
    let lne = luma_ldr(tonemap_rgb(load_hdr(ip + vec2<i32>(1, -1), max_c).rgb, mode));
    let lsw = luma_ldr(tonemap_rgb(load_hdr(ip + vec2<i32>(-1, 1), max_c).rgb, mode));
    let lse = luma_ldr(tonemap_rgb(load_hdr(ip + vec2<i32>(1, 1), max_c).rgb, mode));
    let edge_h = abs((lnw + lne) - 2.0 * ln) + 2.0 * abs((lw + le) - 2.0 * lm) + abs((lsw + lse) - 2.0 * ls);
    let edge_v = abs((lnw + lsw) - 2.0 * lw) + 2.0 * abs((ln + ls) - 2.0 * lm) + abs((lne + lse) - 2.0 * le);
    let is_horiz = edge_h >= edge_v;
    let avg_l = (2.0 * (ln + ls + le + lw) + (lnw + lne + lsw + lse)) / 12.0;
    let subpix = clamp(abs(avg_l - lm) / max(lrange, 1e-4), 0.0, 1.0);
    let blend = smoothstep(0.0, 1.0, subpix) * smoothstep(0.0, 1.0, subpix) * 0.65;
    let perp = select(
        select(tm_w, tm_e, abs(le - lm) >= abs(lw - lm)),
        select(tm_n, tm_s, abs(ls - lm) >= abs(ln - lm)),
        is_horiz,
    );
    return vec4<f32>(mix(tm_m, perp, blend), c.a);
}
