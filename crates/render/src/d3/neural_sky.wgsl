// Lightweight MRT Sky Pass outputting clean sky color + camera-rotation motion vectors + far depth.

struct CameraUniform {
    view_proj: mat4x4<f32>,
    cam_rot: mat4x4<f32>,
    params: vec4<f32>, // (inv_p00, inv_p11, vp_w, vp_h)
    prev_view_proj: mat4x4<f32>,
}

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

@group(0) @binding(0) var<uniform> cam: CameraUniform;
@group(0) @binding(1) var<uniform> env: LightsEnvUniform;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
}

struct GbufOut {
    @location(0) base_color: vec4<f32>,
    @location(1) normal_rough: vec4<f32>,
    @location(2) motion_depth: vec4<f32>,
    @location(3) albedo_mat: vec4<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VsOut {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    let ndc = uv * 2.0 - 1.0;
    return VsOut(vec4<f32>(ndc, 0.99999, 1.0), ndc);
}

fn sky_hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let r = q + dot(q, q + 45.32);
    return fract(r.x * r.y);
}

fn sky_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = sky_hash(i);
    let b = sky_hash(i + vec2<f32>(1.0, 0.0));
    let c = sky_hash(i + vec2<f32>(0.0, 1.0));
    let d = sky_hash(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

@fragment
fn fs_main(in: VsOut) -> GbufOut {
    let view_ray = normalize(vec3<f32>(in.ndc.x * cam.params.x, in.ndc.y * cam.params.y, -1.0));
    let rot3 = mat3x3<f32>(cam.cam_rot[0].xyz, cam.cam_rot[1].xyz, cam.cam_rot[2].xyz);
    let dir = normalize(rot3 * view_ray);

    var sky_col = env.fog_sky[2].rgb;
    if (env.fog_sky[1].w >= 0.5) {
        let dy = clamp(dir.y, -1.0, 1.0);
        sky_col = select(
            mix(env.fog_sky[3].rgb, env.fog_sky[4].rgb, smoothstep(0.0, 0.45, -dy)),
            mix(env.fog_sky[3].rgb, env.fog_sky[2].rgb, smoothstep(0.0, 0.72, dy)),
            dy >= 0.0,
        );
        if (env.dir_hemi[0].w > 0.5) {
            let sun_dir = normalize(-env.dir_hemi[0].xyz);
            let sun_cos = max(dot(dir, sun_dir), 0.0);
            let sun_rgb = env.dir_hemi[1].rgb;
            let mie = pow(sun_cos, 6.0) * 0.28 + pow(sun_cos, 48.0) * 0.55;
            let disc = smoothstep(0.9985, 0.9996, sun_cos) * 2.2;
            sky_col = sky_col + sun_rgb * (mie + disc);
        }
        if (dir.y > 0.03) {
            let cp = dir.xz / (dir.y + 0.14) * 1.45;
            let c1 = sky_noise(cp * 1.4 + vec2<f32>(1.3, 0.7));
            let c2 = sky_noise(cp * 3.1 - vec2<f32>(2.4, 1.9));
            let c3 = sky_noise(cp * 6.5 + vec2<f32>(4.1, -3.2));
            let cloud = smoothstep(0.47, 0.76, c1 * 0.55 + c2 * 0.30 + c3 * 0.15) * smoothstep(0.03, 0.24, dir.y);
            let cloud_tint = mix(env.fog_sky[3].rgb * 1.15, vec3<f32>(1.05, 0.96, 0.84), 0.65);
            sky_col = mix(sky_col, cloud_tint, cloud * 0.38);
        }
    }

    // Exact camera-rotation motion vector for sky infinity point
    let curr_clip = cam.view_proj * vec4<f32>(dir * 160.0, 1.0);
    let prev_clip = cam.prev_view_proj * vec4<f32>(dir * 160.0, 1.0);
    let curr_uv = vec2<f32>(curr_clip.x / max(abs(curr_clip.w), 1e-5) * 0.5 + 0.5, 0.5 - curr_clip.y / max(abs(curr_clip.w), 1e-5) * 0.5);
    let prev_uv = vec2<f32>(prev_clip.x / max(abs(prev_clip.w), 1e-5) * 0.5 + 0.5, 0.5 - prev_clip.y / max(abs(prev_clip.w), 1e-5) * 0.5);

    var out: GbufOut;
    out.base_color = vec4<f32>(sky_col, 1.0);
    out.normal_rough = vec4<f32>(0.0, 1.0, 0.0, 1.0);
    out.motion_depth = vec4<f32>(curr_uv - prev_uv, 160.0, 0.0); // class = 0.0 => sky
    out.albedo_mat = vec4<f32>(sqrt(clamp(sky_col, vec3<f32>(0.0), vec3<f32>(1.0))), 1.0);
    return out;
}
