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
fn sky_hash2(p: vec2<f32>) -> f32 {
    let h = dot(p, vec2<f32>(127.1, 311.7));
    return fract(sin(h) * 43758.5453123);
}

fn sky_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = sky_hash2(i);
    let b = sky_hash2(i + vec2<f32>(1.0, 0.0));
    let c = sky_hash2(i + vec2<f32>(0.0, 1.0));
    let d = sky_hash2(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn sky_fbm(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var v = 0.0;
    var a = 0.52;
    let m = mat2x2<f32>(vec2<f32>(0.80, -0.60), vec2<f32>(0.60, 0.80));
    for (var i: u32 = 0u; i < 4u; i = i + 1u) {
        v = v + a * sky_noise(p);
        p = m * (p * 2.07) + vec2<f32>(13.7, 7.3);
        a = a * 0.48;
    }
    return v;
}

@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    if (env.fog_sky[1].w < 0.5) { return vec4<f32>(env.fog_sky[2].rgb, 1.0); }
    let rd = normalize(in.ray_dir);
    let dy = rd.y;
    var sky = select(
        mix(env.fog_sky[3].rgb, env.fog_sky[4].rgb, smoothstep(0.0, 0.45, -dy)),
        mix(env.fog_sky[3].rgb, env.fog_sky[2].rgb, smoothstep(0.0, 0.52, dy)),
        dy >= 0.0,
    );
    if (env.dir_hemi[0].w > 0.5 && dy > -0.05) {
        let sun_dir = normalize(-env.dir_hemi[0].xyz);
        let sun_dot = max(dot(rd, sun_dir), 0.0);
        let sun_col = env.dir_hemi[1].rgb;
        // Physical Mie forward-scattering halo + crisp solar corona
        let mie_wide = pow(sun_dot, 5.0) * 0.28;
        let mie_tight = pow(sun_dot, 48.0) * 0.65;
        let sun_disc = smoothstep(0.9982, 0.9994, sun_dot) * 4.5;
        let horiz_glow = exp(-max(dy, 0.0) * 6.5) * (0.12 + 0.22 * pow(sun_dot, 2.0));
        sky = sky + sun_col * (mie_wide + mie_tight + sun_disc + horiz_glow);

        // Dramatic golden-hour sunlit stratocumulus & cirrus cloud banks above canyon mesas!
        if (dy > 0.015) {
            let cloud_uv = rd.xz / (dy + 0.13) * 0.36 + vec2<f32>(1.8, -1.1);
            let n1 = sky_fbm(cloud_uv);
            let n2 = sky_fbm(cloud_uv * 2.55 + vec2<f32>(4.2, -2.7));
            let cloud_mask = smoothstep(0.42, 0.72, n1 * 0.68 + n2 * 0.38);
            let fade = smoothstep(0.015, 0.075, dy) * (1.0 - smoothstep(0.55, 0.92, dy) * 0.45);
            let cov = cloud_mask * fade * 0.78;
            // Warm backlit sunlit apricot-gold cloud crests & cool slate-indigo undersides
            let light_sample = sky_fbm(cloud_uv + sun_dir.xz * 0.15);
            let lit_edge = clamp((n1 - light_sample) * 3.2 + 0.50 + pow(sun_dot, 3.0) * 0.48, 0.0, 1.35);
            let cloud_shadow = mix(env.fog_sky[2].rgb * 0.58 + vec3<f32>(0.14, 0.14, 0.18), env.fog_sky[3].rgb * 0.68, 0.38);
            let cloud_lit = mix(vec3<f32>(1.00, 0.92, 0.80), sun_col * 1.24, 0.52);
            let cloud_col = mix(cloud_shadow, cloud_lit, clamp(lit_edge, 0.0, 1.0));
            sky = mix(sky, cloud_col, cov);
        }
    }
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
    let env_rad = sample_env_sky(r, rough) * min(env.dir_hemi[2].w * 2.0, 1.0);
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
