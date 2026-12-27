// ReSTIR DI Pass 1: Initial Candidate RIS (12 random lights) + Single Visibility Shadow Ray
// + Motion-Vector Temporal Reservoir Reuse from Previous Frame (Bitterli et al. 2020).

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
@group(1) @binding(3) var t_prev_res: texture_2d<f32>;   // prev frame (y_idx, w_sum, M, W)
@group(1) @binding(4) var t_prev_depth: texture_2d<f32>; // prev frame motion_depth
@group(1) @binding(5) var t_prev_norm: texture_2d<f32>;  // prev frame normal_rough
@group(1) @binding(6) var s_linear: sampler;
@group(1) @binding(7) var<uniform> rlights: ReStirLightsUniform;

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

fn eval_target_pdf(
    wp: vec3<f32>,
    n: vec3<f32>,
    v: vec3<f32>,
    albedo: vec3<f32>,
    rough: f32,
    light: ReStirLight,
) -> f32 {
    let to_l = light.pos_range.xyz - wp;
    let d2 = dot(to_l, to_l);
    let rng = max(light.pos_range.w, 0.1);
    if (d2 >= rng * rng) {
        return 0.0;
    }
    let d = sqrt(max(d2, 1e-5));
    let l = to_l / d;
    let ndl = max(dot(n, l), 0.0);
    if (ndl <= 1e-4) {
        return 0.0;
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
    let rad = (diff + spec) * light.col_intensity.rgb * (light.col_intensity.w * att * ndl);
    return max(dot(rad, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0);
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
    for (var s: u32 = 1u; s <= 8u; s = s + 1u) {
        let t = (f32(s) - 0.35) / 8.0;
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
    let count = min(u32(rlights.header.x + 0.5), 128u);
    if (md.w < 0.5 || count == 0u) {
        return vec4<f32>(-1.0, 0.0, 0.0, 0.0);
    }

    let nr = textureLoad(t_normal_rough, ip, 0);
    let am = textureLoad(t_albedo_mat, ip, 0);
    let n = normalize(select(vec3<f32>(0.0, 1.0, 0.0), nr.xyz, length(nr.xyz) > 1e-4));
    let rough = clamp(nr.w, 0.05, 1.0);
    let albedo = am.rgb * am.rgb;
    let wp = reconstruct_world_pos(in.uv, md.z);
    let v = normalize(-wp);
    let frame_idx = u32(rlights.header.y);

    var seed = u32(ip.x) * 1973u + u32(ip.y) * 9277u + frame_idx * 26699u + 17u;

    // -------------------------------------------------------------------------
    // STEP 1: Initial Candidate RIS (M_cand = 12 random lights from N-light pool)
    // -------------------------------------------------------------------------
    var res_y: i32 = -1;
    var res_w_sum: f32 = 0.0;
    var res_m: f32 = 0.0;
    var res_p_hat: f32 = 0.0;

    let inv_p_src = f32(count); // uniform source PDF = 1 / N
    for (var c: u32 = 0u; c < 12u; c = c + 1u) {
        let cand_i = min(u32(rand01(&seed) * f32(count)), count - 1u);
        let p_hat = eval_target_pdf(wp, n, v, albedo, rough, rlights.lights[cand_i]);
        let w_i = p_hat * inv_p_src;
        res_w_sum = res_w_sum + w_i;
        res_m = res_m + 1.0;
        if (w_i > 0.0 && rand01(&seed) * res_w_sum < w_i) {
            res_y = i32(cand_i);
            res_p_hat = p_hat;
        }
    }

    var res_W: f32 = 0.0;
    if (res_y >= 0 && res_p_hat > 1e-6 && res_m > 0.0) {
        res_W = min(res_w_sum / (res_m * res_p_hat), 64.0);
        // STEP 2: Single Visibility Check Ray for Winning Candidate (Bitterli et al. Alg. 4)
        let lt = rlights.lights[u32(res_y)];
        let j = vec3<f32>(rand01(&seed) - 0.5, rand01(&seed) - 0.5, rand01(&seed) - 0.5) * 0.34;
        let vis = march_soft_shadow(wp, n, lt.pos_range.xyz, j);
        res_W = res_W * vis;
        res_w_sum = res_p_hat * res_W * res_m;
    }

    // -------------------------------------------------------------------------
    // STEP 3: Temporal Reservoir Reuse via Per-Pixel Motion Vectors
    // -------------------------------------------------------------------------
    let prev_uv = in.uv - md.xy;
    let in_bounds = prev_uv.x > 0.002 && prev_uv.x < 0.998 && prev_uv.y > 0.002 && prev_uv.y < 0.998;
    if (in_bounds && frame_idx > 0u) {
        let prev_ip = clamp(vec2<i32>(prev_uv * vp_size), vec2<i32>(0), vec2<i32>(vp_size) - vec2<i32>(1));
        let p_md = textureLoad(t_prev_depth, prev_ip, 0);
        let p_nr = textureLoad(t_prev_norm, prev_ip, 0);
        let p_n = normalize(select(vec3<f32>(0.0, 1.0, 0.0), p_nr.xyz, length(p_nr.xyz) > 1e-4));
        let depth_rel = abs(p_md.z - md.z) / max(md.z, 0.25);
        if (p_md.w > 0.5 && depth_rel < 0.075 && dot(p_n, n) > 0.85) {
            let p_res = textureLoad(t_prev_res, prev_ip, 0);
            let py = i32(p_res.x + 0.5);
            let pm = min(p_res.z, 20.0); // Cap temporal history confidence so moving sparks respond briskly!
            let pW = max(p_res.w, 0.0);
            if (py >= 0 && u32(py) < count && pm > 0.5 && pW > 0.0) {
                let p_hat_curr = eval_target_pdf(wp, n, v, albedo, rough, rlights.lights[u32(py)]);
                let w_prev = p_hat_curr * pW * pm;
                res_w_sum = res_w_sum + w_prev;
                res_m = res_m + pm;
                if (w_prev > 0.0 && rand01(&seed) * res_w_sum < w_prev) {
                    res_y = py;
                    res_p_hat = p_hat_curr;
                }
            }
        }
    }

    if (res_y >= 0 && res_p_hat > 1e-6 && res_m > 0.0) {
        res_W = min(res_w_sum / (res_m * res_p_hat), 64.0);
    } else {
        res_W = 0.0;
    }

    return vec4<f32>(f32(res_y), min(res_w_sum, 4096.0), min(res_m, 32.0), res_W);
}
