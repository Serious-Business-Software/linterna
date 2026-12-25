struct CameraUniform { view_proj: mat4x4<f32>, cam_rot: mat4x4<f32>, params: vec4<f32> }
struct LightsEnvUniform {
    dir_hemi: array<vec4<f32>, 4>,
    point_pos: array<vec4<f32>, 8>,
    point_color: array<vec4<f32>, 8>,
    spot_dir: array<vec4<f32>, 8>,
    spot_extra: array<vec4<f32>, 8>,
    fog_sky: array<vec4<f32>, 5>,
    shadow_vp: mat4x4<f32>,
    shadow_params: vec4<f32>,
}
struct DrawUniform {
    model: mat4x4<f32>,
    normal_cols: array<vec4<f32>, 3>,
    base_color: vec4<f32>,
    emissive: vec4<f32>,
    params: vec4<f32>,
}
@group(0) @binding(0) var<uniform> cam: CameraUniform;
@group(0) @binding(1) var<uniform> env: LightsEnvUniform;
@group(1) @binding(0) var<uniform> draw: DrawUniform;
@group(2) @binding(0) var shadow_tex: texture_depth_2d;
@group(2) @binding(1) var shadow_samp: sampler_comparison;
struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_n: vec3<f32>,
    @location(2) uv: vec2<f32>,
}
@vertex
fn vs_main(@location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>) -> VsOut {
    let wp = draw.model * vec4<f32>(pos, 1.0);
    let n = draw.normal_cols[0].xyz * normal.x + draw.normal_cols[1].xyz * normal.y + draw.normal_cols[2].xyz * normal.z;
    return VsOut(cam.view_proj * wp, wp.xyz, normalize(n), uv);
}
fn eval_light(
    n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, rad: vec3<f32>,
    albedo: vec3<f32>, f0: vec3<f32>, rough: f32, metal: f32, toon: bool,
) -> vec3<f32> {
    let ndl = max(dot(n, l), 0.0);
    if (ndl <= 0.0) { return vec3<f32>(0.0); }
    let h = normalize(v + l);
    let ndh = max(dot(n, h), 0.0);
    if (toon) {
        let band = select(0.15, select(0.55, 1.0, ndl > 0.65), ndl > 0.2);
        let sp = select(0.0, 0.35, pow(ndh, mix(16.0, 96.0, 1.0 - rough)) > 0.85);
        return (albedo * band + vec3<f32>(sp)) * rad;
    }
    let a = rough * rough;
    let a2 = a * a;
    let r1 = rough + 1.0;
    let k = (r1 * r1) / 8.0;
    let ndv = max(dot(n, v), 0.001);
    let denom = ndh * ndh * (a2 - 1.0) + 1.0;
    let ndf = a2 / (3.14159265 * denom * denom + 1e-6);
    let g = (ndv / (ndv * (1.0 - k) + k)) * (ndl / (ndl * (1.0 - k) + k));
    let fres = f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - max(dot(h, v), 0.0), 0.0, 1.0), 5.0);
    let spec = (ndf * g * fres) / max(4.0 * ndv * ndl, 1e-4);
    let kd = (vec3<f32>(1.0) - fres) * (1.0 - metal);
    return (kd * albedo / 3.14159265 + spec) * rad * ndl;
}
struct SkyOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) ray_dir: vec3<f32>,
}
@vertex
fn vs_sky(@builtin(vertex_index) vi: u32) -> SkyOut {
    let ndc = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u)) * 2.0 - 1.0;
    let ray = (cam.cam_rot * vec4<f32>(ndc.x * cam.params.x, ndc.y * cam.params.y, -1.0, 0.0)).xyz;
    return SkyOut(vec4<f32>(ndc, 1.0, 1.0), ray);
}
@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    if (env.fog_sky[1].w < 0.5) { return vec4<f32>(env.fog_sky[2].rgb, 1.0); }
    let dy = normalize(in.ray_dir).y;
    let sky = select(
        mix(env.fog_sky[3].rgb, env.fog_sky[4].rgb, smoothstep(0.0, 0.45, -dy)),
        mix(env.fog_sky[3].rgb, env.fog_sky[2].rgb, smoothstep(0.0, 0.45, dy)),
        dy >= 0.0,
    );
    return vec4<f32>(sky, 1.0);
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
fn eval_ibl_spec(n: vec3<f32>, v: vec3<f32>, f0: vec3<f32>, rough: f32) -> vec3<f32> {
    let ndv = max(dot(n, v), 0.001);
    let r = reflect(-v, n);
    let fres_r = f0 + (max(vec3<f32>(1.0 - rough), f0) - f0) * pow(clamp(1.0 - ndv, 0.0, 1.0), 5.0);
    var env_rad = sample_env_sky(r, rough) * (0.50 + 0.50 * env.dir_hemi[2].w);
    if (env.dir_hemi[0].w > 0.5) {
        let dl = normalize(-env.dir_hemi[0].xyz);
        let rdl = max(dot(r, dl), 0.0);
        let gloss = (1.0 - rough) * (1.0 - rough);
        let sun_lobe = pow(rdl, mix(4.0, 96.0, gloss)) * gloss * 0.35;
        env_rad = env_rad + env.dir_hemi[1].rgb * min(env.dir_hemi[1].w, 4.0) * sun_lobe;
    }
    return fres_r * env_rad * (1.0 - rough * 0.45);
}
fn shadow_vis(wp: vec3<f32>, n: vec3<f32>, dl: vec3<f32>) -> f32 {
    let nb = n * (env.shadow_params.z * (1.25 - max(dot(n, dl), 0.0)));
    let sc = env.shadow_vp * vec4<f32>(wp + nb, 1.0);
    let suv = vec2<f32>(sc.x * 0.5 + 0.5, 0.5 - sc.y * 0.5);
    let d = sc.z / sc.w;
    let ts = env.shadow_params.y * 0.5;
    let pcf = 0.25 * (
        textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(-ts, -ts), d)
        + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(ts, -ts), d)
        + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(-ts, ts), d)
        + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(ts, ts), d)
    );
    let oob = suv.x <= 0.0 || suv.x >= 1.0 || suv.y <= 0.0 || suv.y >= 1.0 || d <= 0.0 || d >= 1.0;
    return select(select(1.0, pcf, env.shadow_params.x > 0.5), 1.0, oob);
}
@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let albedo = draw.base_color.rgb;
    if (draw.params.w > 1.5) { return vec4<f32>(apply_fog(albedo + draw.emissive.rgb, in.world_pos), draw.base_color.a); }
    let n = normalize(in.world_n);
    if (env.dir_hemi[0].w < 0.5 && env.dir_hemi[3].w < 0.5) {
        let amb = env.dir_hemi[2].rgb * env.dir_hemi[2].w;
        let ndl = max(dot(n, normalize(vec3<f32>(0.35, 0.75, 0.55))), 0.0);
        return vec4<f32>(apply_fog(albedo * (amb + vec3<f32>(0.25 * ndl)) + draw.emissive.rgb, in.world_pos), draw.base_color.a);
    }
    let toon = draw.params.w > 0.5;
    let rough = clamp(draw.params.x, 0.045, 1.0);
    let metal = clamp(draw.params.y, 0.0, 1.0);
    let v = normalize(-in.world_pos);
    let f0 = mix(vec3<f32>(0.04), albedo, metal);
    var lit = vec3<f32>(0.0);
    let dl = normalize(-env.dir_hemi[0].xyz);
    let svis = shadow_vis(in.world_pos, n, dl);
    if (env.dir_hemi[0].w > 0.5) {
        lit = lit + eval_light(n, v, dl, env.dir_hemi[1].rgb * env.dir_hemi[1].w * svis, albedo, f0, rough, metal, toon);
    }
    for (var i: u32 = 0u; i < 8u; i = i + 1u) {
        if (f32(i) >= env.dir_hemi[3].w) { break; }
        let lp = env.point_pos[i];
        let lc = env.point_color[i];
        let to_l = lp.xyz - in.world_pos;
        let d = length(to_l);
        let l = to_l / max(d, 1e-4);
        let ratio = clamp(d / max(lp.w, 1e-3), 0.0, 1.0);
        let win = max(1.0 - ratio * ratio * ratio * ratio, 0.0);
        var att = (win * win) / (d * d + 1.0);
        if (env.spot_extra[i].y > 0.5) {
            let cd = dot(-l, normalize(env.spot_dir[i].xyz));
            att = att * clamp((cd - env.spot_extra[i].x) / max(env.spot_dir[i].w - env.spot_extra[i].x, 1e-4), 0.0, 1.0);
        }
        lit = lit + eval_light(n, v, l, lc.rgb * lc.w * att, albedo, f0, rough, metal, toon);
    }
    let h_t = select(n.y * 0.5 + 0.5, select(0.0, 1.0, n.y >= 0.0), toon);
    let hemi = mix(env.dir_hemi[3].rgb, env.dir_hemi[2].rgb, h_t);
    let rim = select(0.0, select(0.0, 0.12, 1.0 - max(dot(n, v), 0.0) > 0.72), toon);
    let amb = hemi * env.dir_hemi[2].w * albedo * select(1.0 - metal * 0.75, 1.0, toon);
    let ibl = select(eval_ibl_spec(n, v, f0, rough), vec3<f32>(0.0), toon);
    let col = apply_fog(lit + amb + ibl + vec3<f32>(rim) * albedo + draw.emissive.rgb, in.world_pos);
    return vec4<f32>(col, draw.base_color.a);
}
