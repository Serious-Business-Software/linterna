struct CameraUniform { view_proj: mat4x4<f32>, cam_rot: mat4x4<f32>, params: vec4<f32> }
struct LightsEnvUniform { dir_hemi: array<vec4<f32>, 4>, point_pos: array<vec4<f32>, 8>, point_color: array<vec4<f32>, 8>, spot_dir: array<vec4<f32>, 8>, spot_extra: array<vec4<f32>, 8>, fog_sky: array<vec4<f32>, 5>, shadow_vp: mat4x4<f32>, shadow_params: vec4<f32> }
struct DrawUniform { model: mat4x4<f32>, normal_cols: array<vec4<f32>, 3>, base_color: vec4<f32>, emissive: vec4<f32>, params: vec4<f32> }
@group(0) @binding(0) var<uniform> cam: CameraUniform; @group(0) @binding(1) var<uniform> env: LightsEnvUniform; @group(1) @binding(0) var<uniform> draw: DrawUniform;
@group(2) @binding(0) var pages: texture_2d_array<f32>; @group(2) @binding(1) var samp: sampler; @group(3) @binding(0) var shadow_tex: texture_depth_2d; @group(3) @binding(1) var shadow_samp: sampler_comparison;
struct VsOut { @builtin(position) cp: vec4<f32>, @location(0) wp: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) nuv: vec2<f32>, @location(3) rn: vec3<f32>, @location(4) un: vec3<f32>, @location(5) fn_: vec3<f32> }
struct ShOut { @builtin(position) cp: vec4<f32>, @location(0) uv: vec2<f32> }
fn q_xy(vi: u32) -> vec2<f32> { return vec2<f32>(select(-1.0, 1.0, vi == 1u || vi == 2u || vi == 4u), select(-1.0, 1.0, vi >= 2u && vi != 3u)); }
fn q_wp(q: vec2<f32>) -> vec3<f32> { return draw.model[3].xyz + draw.model[0].xyz * q.x + draw.model[1].xyz * q.y; }
@vertex fn vs_main(@builtin(vertex_index) vi: u32) -> VsOut { let q = q_xy(vi); let wp = q_wp(q); let quv = vec2<f32>(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5); return VsOut(cam.view_proj * vec4<f32>(wp, 1.0), wp, draw.normal_cols[0].xy + quv * draw.normal_cols[0].zw, draw.normal_cols[1].xy + quv * draw.normal_cols[1].zw, normalize(draw.model[0].xyz), normalize(draw.model[1].xyz), normalize(draw.model[2].xyz)); }
@vertex fn vs_shadow(@builtin(vertex_index) vi: u32) -> ShOut { let q = q_xy(vi); return ShOut(env.shadow_vp * vec4<f32>(q_wp(q), 1.0), draw.normal_cols[0].xy + vec2<f32>(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5) * draw.normal_cols[0].zw); }
@fragment fn fs_shadow(in: ShOut) { if (textureSample(pages, samp, in.uv, u32(draw.normal_cols[2].x)).a * draw.base_color.a < draw.params.z) { discard; } }
fn eval_bb(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, rad: vec3<f32>, alb: vec3<f32>, f0: vec3<f32>, r: f32, m: f32) -> vec3<f32> {
    let ndl = max(dot(n, l), 0.0); if (ndl <= 0.0) { return vec3<f32>(0.0); }
    let h = normalize(v + l); let ndh = max(dot(n, h), 0.0); let a2 = r * r * r * r; let k = (r + 1.0) * (r + 1.0) / 8.0; let ndv = max(dot(n, v), 0.001); let den = ndh * ndh * (a2 - 1.0) + 1.0;
    let fr = f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - max(dot(h, v), 0.0), 0.0, 1.0), 5.0);
    return ((vec3<f32>(1.0) - fr) * (1.0 - m) * alb / 3.14159265 + ((a2 / (3.14159265 * den * den + 1e-6)) * (ndv / (ndv * (1.0 - k) + k)) * (ndl / (ndl * (1.0 - k) + k)) * fr) / max(4.0 * ndv * ndl, 1e-4)) * rad * ndl;
}
fn sh_vis_bb(wp: vec3<f32>, n: vec3<f32>, dl: vec3<f32>) -> f32 {
    let sc = env.shadow_vp * vec4<f32>(wp + n * (env.shadow_params.z * (1.25 - max(dot(n, dl), 0.0))), 1.0); let suv = vec2<f32>(sc.x * 0.5 + 0.5, 0.5 - sc.y * 0.5); let d = sc.z / sc.w; let ts = env.shadow_params.y * 0.5;
    let pcf = 0.25 * (textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(-ts, -ts), d) + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(ts, -ts), d) + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(-ts, ts), d) + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(ts, ts), d));
    return select(select(1.0, pcf, env.shadow_params.x > 0.5), 1.0, suv.x <= 0.0 || suv.x >= 1.0 || suv.y <= 0.0 || suv.y >= 1.0 || d <= 0.0 || d >= 1.0);
}
fn fog_bb(rgb: vec3<f32>, wp: vec3<f32>) -> vec3<f32> { return select(rgb, mix(rgb, env.fog_sky[0].rgb, clamp(1.0 - exp(-env.fog_sky[0].w * max(length(wp) - env.fog_sky[1].x, 0.0) * exp(-max(wp.y, 0.0) * max(env.fog_sky[1].y, 0.0))), 0.0, 1.0)), env.fog_sky[0].w > 0.0); }
@fragment fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let tex = textureSample(pages, samp, in.uv, u32(draw.normal_cols[2].x)); let ntex = textureSample(pages, samp, in.nuv, u32(draw.normal_cols[2].y)); let alpha = tex.a * draw.base_color.a; if (alpha < draw.params.z) { discard; }
    let alb = tex.rgb * draw.base_color.rgb; let ns = select(1.055 * pow(max(ntex.rgb, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055, ntex.rgb * 12.92, ntex.rgb <= vec3<f32>(0.0031308)); let nr = (ns * 255.0 - 128.0) / 127.0;
    let n = select(normalize(in.fn_), normalize(in.rn * nr.x + in.un * nr.y + in.fn_ * max(nr.z, 0.01)), draw.normal_cols[2].z > 0.5); let dl = normalize(-env.dir_hemi[0].xyz); let sv = sh_vis_bb(in.wp, n, dl);
    if (env.dir_hemi[0].w < 0.5 && env.dir_hemi[3].w < 0.5) { return vec4<f32>(fog_bb(alb * (env.dir_hemi[2].rgb * env.dir_hemi[2].w + vec3<f32>(0.25 * max(dot(n, normalize(vec3<f32>(0.35, 0.75, 0.55))), 0.0))), in.wp), alpha); }
    let v = normalize(-in.wp); let r = clamp(draw.params.x, 0.045, 1.0); let m = clamp(draw.params.y, 0.0, 1.0); let f0 = mix(vec3<f32>(0.04), alb, m); var lit = vec3<f32>(0.0); if (env.dir_hemi[0].w > 0.5) { lit = lit + eval_bb(n, v, dl, env.dir_hemi[1].rgb * env.dir_hemi[1].w * sv, alb, f0, r, m); }
    for (var i: u32 = 0u; i < 8u; i = i + 1u) { if (f32(i) >= env.dir_hemi[3].w) { break; } let lp = env.point_pos[i]; let lc = env.point_color[i]; let tol = lp.xyz - in.wp; let d = length(tol); let l = tol / max(d, 1e-4); let ra = clamp(d / max(lp.w, 1e-3), 0.0, 1.0); let win = max(1.0 - ra * ra * ra * ra, 0.0); var att = (win * win) / (d * d + 1.0); if (env.spot_extra[i].y > 0.5) { att = att * clamp((dot(-l, normalize(env.spot_dir[i].xyz)) - env.spot_extra[i].x) / max(env.spot_dir[i].w - env.spot_extra[i].x, 1e-4), 0.0, 1.0); } lit = lit + eval_bb(n, v, l, lc.rgb * lc.w * att, alb, f0, r, m); }
    return vec4<f32>(fog_bb(lit + mix(env.dir_hemi[3].rgb, env.dir_hemi[2].rgb, n.y * 0.5 + 0.5) * env.dir_hemi[2].w * alb * (1.0 - m * 0.5), in.wp), alpha);
}
