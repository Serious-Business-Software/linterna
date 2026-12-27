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
@group(0) @binding(0) var<uniform> cam: CameraUniform;
@group(0) @binding(1) var<uniform> env: LightsEnvUniform;
@group(1) @binding(0) var<uniform> draw: DrawUniform;
@group(2) @binding(0) var shadow_tex: texture_depth_2d;
@group(2) @binding(1) var shadow_samp: sampler_comparison;
@group(3) @binding(0) var bc_tex: texture_2d<f32>;
@group(3) @binding(1) var n_tex: texture_2d<f32>;
@group(3) @binding(2) var mr_tex: texture_2d<f32>;
@group(3) @binding(3) var ao_tex: texture_2d<f32>;
@group(3) @binding(4) var em_tex: texture_2d<f32>;
@group(3) @binding(5) var mat_samp: sampler;
struct VsIn {
    @location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv0: vec2<f32>,
    @location(3) tangent: vec4<f32>, @location(4) color: vec4<f32>, @location(5) uv1: vec2<f32>,
}
struct VsOut {
    @builtin(position) clip_pos: vec4<f32>, @location(0) world_pos: vec3<f32>,
    @location(1) world_n: vec3<f32>, @location(2) world_t: vec3<f32>,
    @location(3) tan_w: f32, @location(4) uv: vec2<f32>, @location(5) color: vec4<f32>,
}
@vertex
fn vs_main(v: VsIn) -> VsOut {
    let wp = draw.model * vec4<f32>(v.pos, 1.0);
    let n = draw.normal_cols[0].xyz * v.normal.x + draw.normal_cols[1].xyz * v.normal.y + draw.normal_cols[2].xyz * v.normal.z;
    let wt = (draw.model * vec4<f32>(v.tangent.xyz, 0.0)).xyz;
    let buv = select(v.uv0, v.uv1, draw.uv_off.z > 0.5);
    let uv = vec2<f32>(draw.uv_mat.x * buv.x + draw.uv_mat.z * buv.y + draw.uv_off.x, draw.uv_mat.y * buv.x + draw.uv_mat.w * buv.y + draw.uv_off.y);
    return VsOut(cam.view_proj * wp, wp.xyz, normalize(n), wt, v.tangent.w, uv, v.color);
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
    let dist = length(wp);
    let fd = max(dist - env.fog_sky[1].x, 0.0);
    let hf = exp(-max(wp.y, 0.0) * max(env.fog_sky[1].y, 0.0));
    var fog_col = env.fog_sky[0].rgb;
    if (env.dir_hemi[0].w > 0.5 && dist > 1e-3) {
        let dl = normalize(-env.dir_hemi[0].xyz);
        let sun_align = pow(max(dot(wp / dist, dl), 0.0), 4.0);
        fog_col = mix(fog_col, env.dir_hemi[1].rgb * 1.05, sun_align * 0.42);
    }
    return mix(rgb, fog_col, clamp(1.0 - exp(-dens * fd * hf), 0.0, 1.0));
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
    let suv = vec2<f32>(sc.x * 0.5 + 0.5, 0.5 - sc.y * 0.5); let d = sc.z / sc.w; let ts = env.shadow_params.y * 2.15;
    let pcf = (
        textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(-ts, -ts), d)
        + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(0.0, -ts), d)
        + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(ts, -ts), d)
        + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(-ts, 0.0), d)
        + textureSampleCompare(shadow_tex, shadow_samp, suv, d)
        + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(ts, 0.0), d)
        + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(-ts, ts), d)
        + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(0.0, ts), d)
        + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(ts, ts), d)
    ) * 0.1111111;
    let soft_sh = mix(0.18, 1.0, pcf);
    return select(select(1.0, soft_sh, env.shadow_params.x > 0.5), 1.0, suv.x <= 0.0 || suv.x >= 1.0 || suv.y <= 0.0 || suv.y >= 1.0 || d <= 0.0 || d >= 1.0);
}
@fragment
fn fs_main(in: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let bc = textureSample(bc_tex, mat_samp, in.uv);
    let nt = textureSample(n_tex, mat_samp, in.uv).xyz * 2.0 - 1.0;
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
    var rough = clamp(draw.params.x * mr.g, 0.045, 1.0);
    let metal = clamp(draw.params.y * mr.b, 0.0, 1.0);
    // High-frequency crisp soil/sand/stone micro-grain relief for matte terrain up close (zero blurry floor!)
    if (!toon && rough > 0.62) {
        let gp = in.uv * 420.0;
        let g1 = sin(gp.x * 1.37 + sin(gp.y * 1.19)) * cos(gp.y * 1.43 - gp.x * 0.71);
        let g2 = sin(gp.x * 3.11 - gp.y * 2.73) * cos(gp.y * 2.91 + gp.x * 1.87);
        let grain = (g1 * 0.6 + g2 * 0.4);
        let n_off = vec3<f32>(cos(gp.x * 1.37) * 0.045, 0.0, cos(gp.y * 1.43) * 0.045) * (rough - 0.55);
        n = normalize(n + n_off);
        rough = clamp(rough + grain * 0.06, 0.45, 0.99);
    }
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
