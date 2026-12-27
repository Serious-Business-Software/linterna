// Naive Reference Many-Light Direct Illumination Pass (O(N) brute-force evaluation).
// Loops over ALL dynamic point lights (up to 128) per pixel with full GGX specular + diffuse
// and per-light 10-step screen-space soft shadow ray marching against the depth G-buffer.

struct CameraUniform {
    view_proj: mat4x4<f32>,
    cam_rot: mat4x4<f32>,
    params: vec4<f32>, // (inv_p00, inv_p11, vp_w, vp_h)
    prev_view_proj: mat4x4<f32>,
}

struct ReStirLight {
    pos_range: vec4<f32>,     // (cam_rel_pos.xyz, range)
    col_intensity: vec4<f32>, // (linear_rgb.xyz, intensity)
}

struct ReStirLightsUniform {
    header: vec4<f32>, // (light_count, frame_index, vp_w, vp_h)
    lights: array<ReStirLight, 128>,
}

@group(0) @binding(0) var<uniform> cam: CameraUniform;
@group(1) @binding(0) var t_normal_rough: texture_2d<f32>;
@group(1) @binding(1) var t_motion_depth: texture_2d<f32>;
@group(1) @binding(2) var t_albedo_mat: texture_2d<f32>;
@group(1) @binding(3) var s_linear: sampler;
@group(1) @binding(4) var<uniform> rlights: ReStirLightsUniform;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VsOut {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    let clip = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    return VsOut(clip, uv);
}

fn reconstruct_world_pos(uv: vec2<f32>, lin_depth: f32) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let view_p = vec3<f32>(ndc.x * cam.params.x * lin_depth, ndc.y * cam.params.y * lin_depth, -lin_depth);
    let rot3 = mat3x3<f32>(cam.cam_rot[0].xyz, cam.cam_rot[1].xyz, cam.cam_rot[2].xyz);
    return rot3 * view_p;
}

fn pcg_hash(v_in: u32) -> u32 {
    var s = v_in * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

fn rand01(seed: ptr<function, u32>) -> f32 {
    *seed = pcg_hash(*seed);
    return f32(*seed & 0x00FFFFFFu) / 16777216.0;
}

fn eval_ggx_point(
    wp: vec3<f32>,
    n: vec3<f32>,
    v: vec3<f32>,
    albedo: vec3<f32>,
    rough: f32,
    light: ReStirLight,
) -> vec3<f32> {
    let to_l = light.pos_range.xyz - wp;
    let d2 = dot(to_l, to_l);
    let rng = max(light.pos_range.w, 0.1);
    if (d2 >= rng * rng) {
        return vec3<f32>(0.0);
    }
    let d = sqrt(max(d2, 1e-5));
    let l = to_l / d;
    let ndl = max(dot(n, l), 0.0);
    if (ndl <= 1e-4) {
        return vec3<f32>(0.0);
    }
    let ra = clamp(d / rng, 0.0, 1.0);
    let win = max(1.0 - ra * ra * ra * ra, 0.0);
    let att = (win * win) / (d2 + 0.55);

    let h = normalize(v + l);
    let ndh = max(dot(n, h), 0.0);
    let ndv = max(dot(n, v), 0.001);
    let a = rough * rough;
    let a2 = a * a;
    let den = ndh * ndh * (a2 - 1.0) + 1.0;
    let ndf = a2 / (3.14159265 * den * den + 1e-5);
    let k = ((rough + 1.0) * (rough + 1.0)) / 8.0;
    let g = (ndv / (ndv * (1.0 - k) + k)) * (ndl / (ndl * (1.0 - k) + k));
    let f0 = vec3<f32>(0.04);
    let fres = f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - max(dot(h, v), 0.0), 0.0, 1.0), 5.0);

    let diff = (vec3<f32>(1.0) - fres) * albedo / 3.14159265;
    let spec = (ndf * g * fres) / max(4.0 * ndv * ndl, 1e-4);
    return (diff + spec) * light.col_intensity.rgb * (light.col_intensity.w * att * ndl);
}

fn march_soft_shadow(
    wp: vec3<f32>,
    n: vec3<f32>,
    light_pos: vec3<f32>,
    jitter: vec3<f32>,
) -> f32 {
    let tgt = light_pos + jitter;
    let to_l = tgt - wp;
    let dist = length(to_l);
    if (dist < 0.25) {
        return 1.0;
    }
    let dir = to_l / dist;
    let march_len = min(dist - 0.18, 16.0);
    if (march_len <= 0.15) {
        return 1.0;
    }
    let origin = wp + n * 0.07;
    var vis = 1.0;
    for (var s: u32 = 1u; s <= 10u; s = s + 1u) {
        let t = (f32(s) - 0.35) / 10.0;
        let sp = origin + dir * (march_len * t * t);
        let sc = cam.view_proj * vec4<f32>(sp, 1.0);
        if (sc.w <= 0.05) {
            continue;
        }
        let suv = vec2<f32>(sc.x / sc.w * 0.5 + 0.5, 0.5 - sc.y / sc.w * 0.5);
        if (suv.x < 0.004 || suv.x > 0.996 || suv.y < 0.004 || suv.y > 0.996) {
            continue;
        }
        let hit_md = textureSampleLevel(t_motion_depth, s_linear, suv, 0.0);
        if (hit_md.w < 0.5) {
            continue;
        }
        let step_d = -dot(cam.cam_rot[2].xyz, sp);
        let delta = step_d - hit_md.z;
        let thick = 0.08 + step_d * 0.025;
        if (delta > 0.05 && delta < thick * 3.5) {
            let penumbra = smoothstep(0.05, thick, delta) * (1.0 - smoothstep(thick * 1.4, thick * 3.5, delta));
            vis = min(vis, 1.0 - penumbra * 0.88);
        }
    }
    return clamp(vis, 0.10, 1.0);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let vp_size = max(rlights.header.zw, vec2<f32>(1.0));
    let ip = clamp(vec2<i32>(in.clip_pos.xy), vec2<i32>(0), vec2<i32>(vp_size) - vec2<i32>(1));
    let md = textureLoad(t_motion_depth, ip, 0);
    if (md.w < 0.5) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let nr = textureLoad(t_normal_rough, ip, 0);
    let am = textureLoad(t_albedo_mat, ip, 0);
    let n = normalize(select(vec3<f32>(0.0, 1.0, 0.0), nr.xyz, length(nr.xyz) > 1e-4));
    let rough = clamp(nr.w, 0.05, 1.0);
    let albedo = am.rgb * am.rgb;
    let wp = reconstruct_world_pos(in.uv, md.z);
    let v = normalize(-wp);

    let count = min(u32(rlights.header.x + 0.5), 128u);
    var seed = u32(ip.x) * 1973u + u32(ip.y) * 9277u + u32(rlights.header.y) * 26699u;
    var total = vec3<f32>(0.0);

    // Brute-force O(N) loop over EVERY active light in the scene with per-light soft shadow marching!
    for (var i: u32 = 0u; i < count; i = i + 1u) {
        let lt = rlights.lights[i];
        let contrib = eval_ggx_point(wp, n, v, albedo, rough, lt);
        if (contrib.r + contrib.g + contrib.b > 1e-4) {
            let jx = (rand01(&seed) - 0.5) * 0.34;
            let jy = (rand01(&seed) - 0.5) * 0.34;
            let jz = (rand01(&seed) - 0.5) * 0.34;
            let vis = march_soft_shadow(wp, n, lt.pos_range.xyz, vec3<f32>(jx, jy, jz));
            total = total + contrib * vis;
        }
    }

    return vec4<f32>(min(total, vec3<f32>(12.0)), 1.0);
}
