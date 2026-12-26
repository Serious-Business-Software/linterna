struct CameraUniform { view_proj: mat4x4<f32>, cam_rot: mat4x4<f32>, params: vec4<f32> }
struct LightsEnvUniform {
    dir_hemi: array<vec4<f32>, 4>, point_pos: array<vec4<f32>, 8>, point_color: array<vec4<f32>, 8>,
    spot_dir: array<vec4<f32>, 8>, spot_extra: array<vec4<f32>, 8>, fog_sky: array<vec4<f32>, 5>,
    shadow_vp: mat4x4<f32>, shadow_params: vec4<f32>,
}
struct DrawUniform {
    model: mat4x4<f32>, normal_cols: array<vec4<f32>, 3>,
    base_color: vec4<f32>, emissive: vec4<f32>, params: vec4<f32>,
    uv_mat: vec4<f32>, uv_off: vec4<f32>, tex_flags: vec4<f32>,
}
struct SkinUniform { bones: array<vec4<f32>, 192> }
@group(0) @binding(0) var<uniform> cam: CameraUniform;
@group(0) @binding(1) var<uniform> env: LightsEnvUniform;
@group(1) @binding(0) var<uniform> draw: DrawUniform;
@group(1) @binding(1) var<uniform> skin: SkinUniform;
@group(2) @binding(0) var shadow_tex: texture_depth_2d;
@group(2) @binding(1) var shadow_samp: sampler_comparison;
@group(3) @binding(0) var bc_tex: texture_2d<f32>;
@group(3) @binding(1) var n_tex: texture_2d<f32>;
@group(3) @binding(2) var mr_tex: texture_2d<f32>;
@group(3) @binding(3) var ao_tex: texture_2d<f32>;
@group(3) @binding(4) var em_tex: texture_2d<f32>;
@group(3) @binding(5) var mat_samp: sampler;
struct VsIn {
    @location(0) pos: vec3<f32>, @location(1) qtangent: vec4<f32>, @location(2) color: vec4<f32>,
    @location(3) uv0: vec2<f32>, @location(4) uv1: vec2<f32>,
    @location(5) joints: vec4<u32>, @location(6) weights: vec4<f32>,
}
struct ShadowIn {
    @location(0) pos: vec3<f32>, @location(5) joints: vec4<u32>, @location(6) weights: vec4<f32>,
}
fn decode_qtangent_n(q: vec4<f32>) -> vec3<f32> {
    let qn = normalize(q);
    return vec3<f32>(
        2.0 * (qn.x * qn.z + qn.w * qn.y),
        2.0 * (qn.y * qn.z - qn.w * qn.x),
        1.0 - 2.0 * (qn.x * qn.x + qn.y * qn.y),
    );
}
fn decode_qtangent_t(q: vec4<f32>) -> vec4<f32> {
    let qn = normalize(q);
    let t = vec3<f32>(
        1.0 - 2.0 * (qn.y * qn.y + qn.z * qn.z),
        2.0 * (qn.x * qn.y + qn.w * qn.z),
        2.0 * (qn.x * qn.z - qn.w * qn.y),
    );
    return vec4<f32>(t, select(-1.0, 1.0, q.w >= 0.0));
}
struct SkinOut { p: vec3<f32>, n: vec3<f32>, t: vec3<f32> }
struct VsOut {
    @builtin(position) clip_pos: vec4<f32>, @location(0) world_pos: vec3<f32>,
    @location(1) world_n: vec3<f32>, @location(2) world_t: vec3<f32>,
    @location(3) tan_w: f32, @location(4) uv: vec2<f32>, @location(5) color: vec4<f32>,
}
fn skin_vec(p: vec3<f32>, n: vec3<f32>, t: vec3<f32>, j: vec4<u32>, w: vec4<f32>) -> SkinOut {
    let ws = w.x + w.y + w.z + w.w;
    if (ws <= 1e-4) { return SkinOut(p, n, t); }
    let b0 = min(j.x, 63u) * 3u; let b1 = min(j.y, 63u) * 3u;
    let b2 = min(j.z, 63u) * 3u; let b3 = min(j.w, 63u) * 3u;
    let r0 = skin.bones[b0] * w.x + skin.bones[b1] * w.y + skin.bones[b2] * w.z + skin.bones[b3] * w.w;
    let r1 = skin.bones[b0 + 1u] * w.x + skin.bones[b1 + 1u] * w.y + skin.bones[b2 + 1u] * w.z + skin.bones[b3 + 1u] * w.w;
    let r2 = skin.bones[b0 + 2u] * w.x + skin.bones[b1 + 2u] * w.y + skin.bones[b2 + 2u] * w.z + skin.bones[b3 + 2u] * w.w;
    let p4 = vec4<f32>(p, 1.0);
    let sp = vec3<f32>(dot(r0, p4), dot(r1, p4), dot(r2, p4));
    let sn = vec3<f32>(dot(r0.xyz, n), dot(r1.xyz, n), dot(r2.xyz, n));
    let st = vec3<f32>(dot(r0.xyz, t), dot(r1.xyz, t), dot(r2.xyz, t));
    return SkinOut(sp, sn, st);
}
@vertex
fn vs_shadow(v: ShadowIn) -> @builtin(position) vec4<f32> {
    let s = skin_vec(v.pos, vec3<f32>(0.0), vec3<f32>(0.0), v.joints, v.weights);
    return env.shadow_vp * (draw.model * vec4<f32>(s.p, 1.0));
}
struct AovOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_n: vec3<f32>,
    @location(2) edge: f32,
}
@vertex
fn vs_aov(v: VsIn) -> AovOut {
    let n_loc = decode_qtangent_n(v.qtangent);
    let t_loc = decode_qtangent_t(v.qtangent);
    let s = skin_vec(v.pos, n_loc, t_loc.xyz, v.joints, v.weights);
    let wp = draw.model * vec4<f32>(s.p, 1.0);
    let n = draw.normal_cols[0].xyz * s.n.x + draw.normal_cols[1].xyz * s.n.y + draw.normal_cols[2].xyz * s.n.z;
    return AovOut(cam.view_proj * wp, wp.xyz, normalize(n), 0.0);
}
@vertex
fn vs_aov_wire(v: ShadowIn) -> AovOut {
    let s = skin_vec(v.pos, vec3<f32>(0.0), vec3<f32>(0.0), v.joints, v.weights);
    let wp = draw.model * vec4<f32>(s.p, 1.0);
    let nudged = wp.xyz + cam.cam_rot[2].xyz * min(0.002 * max(length(wp.xyz), 1.0), 0.02);
    return AovOut(cam.view_proj * vec4<f32>(nudged, 1.0), wp.xyz, vec3<f32>(0.0, 0.0, 1.0), 1.0);
}
@fragment
fn fs_aov(in: AovOut) -> @location(0) vec4<f32> {
    let mode = cam.params.x;
    if (mode < 0.5) {
        let d = -dot(cam.cam_rot[2].xyz, in.world_pos);
        let t = clamp((d - cam.params.y) / max(cam.params.z - cam.params.y, 1e-5), 0.0, 1.0);
        let v = u32(floor(t * 16777215.0 + 0.5));
        return vec4<f32>(f32((v >> 16u) & 255u) / 255.0, f32((v >> 8u) & 255u) / 255.0, f32(v & 255u) / 255.0, 1.0);
    }
    if (mode < 1.5) { return vec4<f32>(normalize(in.world_n) * 0.5 + 0.5, 1.0); }
    if (mode < 2.5) { return draw.emissive; }
    return select(vec4<f32>(0.0, 0.0, 0.0, 1.0), vec4<f32>(1.0), in.edge > 0.5);
}
@vertex
fn vs_main(v: VsIn) -> VsOut {
    let n_loc = decode_qtangent_n(v.qtangent);
    let t_loc = decode_qtangent_t(v.qtangent);
    let s = skin_vec(v.pos, n_loc, t_loc.xyz, v.joints, v.weights);
    let wp = draw.model * vec4<f32>(s.p, 1.0);
    let n = draw.normal_cols[0].xyz * s.n.x + draw.normal_cols[1].xyz * s.n.y + draw.normal_cols[2].xyz * s.n.z;
    let wt = (draw.model * vec4<f32>(s.t, 0.0)).xyz;
    let buv = select(v.uv0, v.uv1, draw.uv_off.z > 0.5);
    let uv = vec2<f32>(draw.uv_mat.x * buv.x + draw.uv_mat.z * buv.y + draw.uv_off.x, draw.uv_mat.y * buv.x + draw.uv_mat.w * buv.y + draw.uv_off.y);
    return VsOut(cam.view_proj * wp, wp.xyz, normalize(n), wt, t_loc.w, uv, v.color);
}
fn eval_light(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, rad: vec3<f32>, albedo: vec3<f32>, f0: vec3<f32>, rough: f32, metal: f32, toon: bool) -> vec3<f32> {
    let ndl = max(dot(n, l), 0.0);
    if (ndl <= 0.0) { return vec3<f32>(0.0); }
    let h = normalize(v + l); let ndh = max(dot(n, h), 0.0);
    if (toon) {
        let band = select(0.15, select(0.55, 1.0, ndl > 0.65), ndl > 0.2);
        return (albedo * band + vec3<f32>(select(0.0, 0.35, pow(ndh, mix(16.0, 96.0, 1.0 - rough)) > 0.85))) * rad;
    }
    let a = rough * rough; let a2 = a * a; let k = ((rough + 1.0) * (rough + 1.0)) / 8.0;
    let ndv = max(dot(n, v), 0.001); let den = ndh * ndh * (a2 - 1.0) + 1.0;
    let ndf = a2 / (3.14159265 * den * den + 1e-6);
    let g = (ndv / (ndv * (1.0 - k) + k)) * (ndl / (ndl * (1.0 - k) + k));
    let fres = f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - max(dot(h, v), 0.0), 0.0, 1.0), 5.0);
    return ((vec3<f32>(1.0) - fres) * (1.0 - metal) * albedo / 3.14159265 + (ndf * g * fres) / max(4.0 * ndv * ndl, 1e-4)) * rad * ndl;
}
fn apply_fog(rgb: vec3<f32>, wp: vec3<f32>) -> vec3<f32> {
    let dens = env.fog_sky[0].w;
    if (dens <= 0.0) { return rgb; }
    let fd = max(length(wp) - env.fog_sky[1].x, 0.0);
    let hf = exp(-max(wp.y, 0.0) * max(env.fog_sky[1].y, 0.0));
    return mix(rgb, env.fog_sky[0].rgb, clamp(1.0 - exp(-dens * fd * hf), 0.0, 1.0));
}
fn sample_env_sky(dir: vec3<f32>, rough: f32) -> vec3<f32> {
    if (env.fog_sky[1].w < 0.5) { return env.fog_sky[2].rgb; }
    let dy = clamp(dir.y, -1.0, 1.0);
    let band = mix(0.45, 0.95, rough);
    let sky = select(
        mix(env.fog_sky[3].rgb, env.fog_sky[4].rgb, smoothstep(0.0, band, -dy)),
        mix(env.fog_sky[3].rgb, env.fog_sky[2].rgb, smoothstep(0.0, band, dy)),
        dy >= 0.0,
    );
    let avg = (env.fog_sky[2].rgb + env.fog_sky[3].rgb + env.fog_sky[4].rgb) * 0.333333;
    return mix(sky, avg, rough * rough * 0.72);
}
fn eval_ibl_spec(n: vec3<f32>, v: vec3<f32>, f0: vec3<f32>, rough: f32, ao: f32) -> vec3<f32> {
    let ndv = max(dot(n, v), 0.001);
    let r = reflect(-v, n);
    let fres_r = f0 + (max(vec3<f32>(1.0 - rough), f0) - f0) * pow(clamp(1.0 - ndv, 0.0, 1.0), 5.0);
    let env_rad = sample_env_sky(r, rough) * min(env.dir_hemi[2].w * 2.0, 1.0);
    return fres_r * env_rad * (1.0 - rough * 0.45) * mix(ao, 1.0, (1.0 - rough) * 0.35);
}
fn shadow_vis(wp: vec3<f32>, n: vec3<f32>, dl: vec3<f32>) -> f32 {
    let sc = env.shadow_vp * vec4<f32>(wp + n * (env.shadow_params.z * (1.25 - max(dot(n, dl), 0.0))), 1.0);
    let suv = vec2<f32>(sc.x * 0.5 + 0.5, 0.5 - sc.y * 0.5); let d = sc.z / sc.w; let ts = env.shadow_params.y * 0.5;
    let pcf = 0.25 * (textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(-ts, -ts), d) + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(ts, -ts), d) + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(-ts, ts), d) + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(ts, ts), d));
    return select(select(1.0, pcf, env.shadow_params.x > 0.5), 1.0, suv.x <= 0.0 || suv.x >= 1.0 || suv.y <= 0.0 || suv.y >= 1.0 || d <= 0.0 || d >= 1.0);
}
@fragment
fn fs_main(in: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let bc = textureSample(bc_tex, mat_samp, in.uv);
    let ns = textureSample(n_tex, mat_samp, in.uv);
    let n_xy = ns.rg * 2.0 - 1.0;
    let nt = select(ns.xyz * 2.0 - 1.0, vec3<f32>(n_xy, sqrt(max(1.0 - dot(n_xy, n_xy), 0.0))), draw.tex_flags.z > 0.5);
    let mr = textureSample(mr_tex, mat_samp, in.uv);
    let ao = textureSample(ao_tex, mat_samp, in.uv).r;
    let emt = textureSample(em_tex, mat_samp, in.uv).rgb;
    let alpha = bc.a * draw.base_color.a * in.color.a;
    if (alpha < draw.uv_off.w) { discard; }
    let albedo = bc.rgb * draw.base_color.rgb * in.color.rgb;
    let em = emt * draw.emissive.rgb;
    if (draw.tex_flags.y > 0.5 || draw.params.w > 1.5) { return vec4<f32>(apply_fog(albedo + em, in.world_pos), alpha); }
    var n = normalize(select(-in.world_n, in.world_n, front));
    if (draw.tex_flags.x > 0.5 && length(in.world_t) > 1e-4) {
        let t = normalize(in.world_t - n * dot(n, in.world_t));
        n = normalize(t * nt.x + (cross(n, t) * in.tan_w) * nt.y + n * nt.z);
    }
    if (env.dir_hemi[0].w < 0.5 && env.dir_hemi[3].w < 0.5) {
        let amb = env.dir_hemi[2].rgb * env.dir_hemi[2].w * ao;
        return vec4<f32>(apply_fog(albedo * (amb + vec3<f32>(0.25 * max(dot(n, normalize(vec3<f32>(0.35, 0.75, 0.55))), 0.0))) + em, in.world_pos), alpha);
    }
    let toon = draw.params.w > 0.5;
    let rough_ch = select(mr.g, mr.r, draw.tex_flags.w > 0.5);
    let metal_ch = select(mr.b, mr.g, draw.tex_flags.w > 0.5);
    let rough = clamp(draw.params.x * rough_ch, 0.045, 1.0);
    let metal = clamp(draw.params.y * metal_ch, 0.0, 1.0);
    let v = normalize(-in.world_pos);
    let f0 = mix(vec3<f32>(0.04), albedo, metal);
    var lit = vec3<f32>(0.0);
    let dl = normalize(-env.dir_hemi[0].xyz);
    if (env.dir_hemi[0].w > 0.5) {
        lit = lit + eval_light(n, v, dl, env.dir_hemi[1].rgb * env.dir_hemi[1].w * shadow_vis(in.world_pos, n, dl), albedo, f0, rough, metal, toon);
    }
    for (var i: u32 = 0u; i < 8u; i = i + 1u) {
        if (f32(i) >= env.dir_hemi[3].w) { break; }
        let lp = env.point_pos[i]; let lc = env.point_color[i];
        let to_l = lp.xyz - in.world_pos; let d = length(to_l); let l = to_l / max(d, 1e-4);
        let ra = clamp(d / max(lp.w, 1e-3), 0.0, 1.0); let win = max(1.0 - ra * ra * ra * ra, 0.0);
        var att = (win * win) / (d * d + 1.0);
        if (env.spot_extra[i].y > 0.5) {
            let cd = dot(-l, normalize(env.spot_dir[i].xyz));
            att = att * clamp((cd - env.spot_extra[i].x) / max(env.spot_dir[i].w - env.spot_extra[i].x, 1e-4), 0.0, 1.0);
        }
        lit = lit + eval_light(n, v, l, lc.rgb * lc.w * att, albedo, f0, rough, metal, toon);
    }
    let hemi = mix(env.dir_hemi[3].rgb, env.dir_hemi[2].rgb, select(n.y * 0.5 + 0.5, select(0.0, 1.0, n.y >= 0.0), toon));
    let rim = select(0.0, select(0.0, 0.12, 1.0 - max(dot(n, v), 0.0) > 0.72), toon);
    let amb = hemi * env.dir_hemi[2].w * albedo * ao * select(1.0 - metal * 0.75, 1.0, toon);
    let ibl = select(eval_ibl_spec(n, v, f0, rough, ao), vec3<f32>(0.0), toon);
    return vec4<f32>(apply_fog(lit + amb + ibl + vec3<f32>(rim) * albedo + em, in.world_pos), alpha);
}
