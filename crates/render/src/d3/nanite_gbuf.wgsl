// Lightweight Core 3D Scene G-Buffer Pass for Virtualized Micropolygon Clusters (MRT x4):
//   @location(0) base_color   : Clean lightweight direct-lit base color (no heavy bounce/micro-detail)
//   @location(1) normal_rough : Smooth geometric world-space normal (xyz) + roughness (w)
//   @location(2) motion_depth : Exact screen-space motion vector (xy) + linear depth (z) + surface class (w)
//   @location(3) albedo_mat   : Unlit surface albedo sqrt-encoded (rgb) + baked AO (a)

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

struct NaniteDrawUniform {
    model: mat4x4<f32>,
    normal_cols: array<vec4<f32>, 3>,
    tint: vec4<f32>,
    params: vec4<f32>, // (mode, has_skin, inst_hash, micro_scale)
    prev_model: mat4x4<f32>,
}

struct SkinUniform {
    bones: array<vec4<f32>, 192>,
}

@group(0) @binding(0) var<uniform> cam: CameraUniform;
@group(0) @binding(1) var<uniform> env: LightsEnvUniform;
@group(1) @binding(0) var<uniform> draw: NaniteDrawUniform;
@group(1) @binding(1) var<uniform> skin: SkinUniform;
@group(2) @binding(0) var shadow_tex: texture_depth_2d;
@group(2) @binding(1) var shadow_samp: sampler_comparison;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) rgba_u32: u32,
    @location(3) pbr_u32: u32,
    @location(4) em_u32: u32,
    @location(5) skin_u32: u32,
    @location(6) cluster_meta: u32,
    @location(7) micro_seed: u32,
}

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_n: vec3<f32>,
    @location(2) albedo_op: vec4<f32>,
    @location(3) pbr_params: vec4<f32>, // (rough, metal, ao, sss)
    @location(4) emissive: vec3<f32>,
    @location(5) curr_clip: vec4<f32>,
    @location(6) prev_clip: vec4<f32>,
}

struct GbufOut {
    @location(0) base_color: vec4<f32>,
    @location(1) normal_rough: vec4<f32>,
    @location(2) motion_depth: vec4<f32>,
    @location(3) albedo_mat: vec4<f32>,
}

fn srgb_byte(v: u32) -> f32 {
    let c = f32(v & 255u) / 255.0;
    return c * (c * (c * 0.305306011 + 0.682171111) + 0.012522878);
}

fn unorm_byte(v: u32) -> f32 {
    return f32(v & 255u) / 255.0;
}

fn bone_rows(bi: u32) -> array<vec4<f32>, 3> {
    let base = min(bi, 63u) * 3u;
    return array<vec4<f32>, 3>(skin.bones[base], skin.bones[base + 1u], skin.bones[base + 2u]);
}

@vertex
fn vs_main(v: VsIn) -> VsOut {
    var obj_pos = v.pos;
    var obj_n = v.normal;

    if (draw.params.y > 0.5) {
        let bp = v.skin_u32;
        let b0 = bp & 255u;
        let b1 = (bp >> 8u) & 255u;
        let w0_raw = unorm_byte(bp >> 16u);
        let w1_raw = unorm_byte(bp >> 24u);
        let wsum = max(w0_raw + w1_raw, 1e-4);
        let w0 = w0_raw / wsum;
        let w1 = w1_raw / wsum;

        let r0 = bone_rows(b0);
        let r1 = bone_rows(b1);
        let row0 = r0[0] * w0 + r1[0] * w1;
        let row1 = r0[1] * w0 + r1[1] * w1;
        let row2 = r0[2] * w0 + r1[2] * w1;

        let p4 = vec4<f32>(obj_pos, 1.0);
        obj_pos = vec3<f32>(dot(row0, p4), dot(row1, p4), dot(row2, p4));
        obj_n = vec3<f32>(dot(row0.xyz, obj_n), dot(row1.xyz, obj_n), dot(row2.xyz, obj_n));
    }

    let world_pos = (draw.model * vec4<f32>(obj_pos, 1.0)).xyz;
    let prev_world_pos = (draw.prev_model * vec4<f32>(obj_pos, 1.0)).xyz;
    let norm_lin = mat3x3<f32>(draw.normal_cols[0].xyz, draw.normal_cols[1].xyz, draw.normal_cols[2].xyz);
    let wn = norm_lin * obj_n;

    let albedo = vec3<f32>(
        srgb_byte(v.rgba_u32),
        srgb_byte(v.rgba_u32 >> 8u),
        srgb_byte(v.rgba_u32 >> 16u),
    ) * draw.tint.rgb;
    let opacity = unorm_byte(v.rgba_u32 >> 24u) * draw.tint.a;

    let rough = clamp(unorm_byte(v.pbr_u32), 0.04, 1.0);
    let metal = unorm_byte(v.pbr_u32 >> 8u);
    let ao = max(unorm_byte(v.pbr_u32 >> 16u), 0.14);
    let sss = unorm_byte(v.pbr_u32 >> 24u);

    let em_str = unorm_byte(v.em_u32 >> 24u) * 4.0;
    let em_col = vec3<f32>(
        srgb_byte(v.em_u32),
        srgb_byte(v.em_u32 >> 8u),
        srgb_byte(v.em_u32 >> 16u),
    ) * em_str;

    let curr_clip = cam.view_proj * vec4<f32>(world_pos, 1.0);
    let prev_clip = cam.prev_view_proj * vec4<f32>(prev_world_pos, 1.0);

    var out: VsOut;
    out.clip_pos = curr_clip;
    out.world_pos = world_pos;
    out.world_n = normalize(select(vec3<f32>(0.0, 1.0, 0.0), wn, length(wn) > 1e-5));
    out.albedo_op = vec4<f32>(albedo, opacity);
    out.pbr_params = vec4<f32>(rough, metal, ao, sss);
    out.emissive = em_col;
    out.curr_clip = curr_clip;
    out.prev_clip = prev_clip;
    return out;
}

fn fast_shadow(wp: vec3<f32>, n: vec3<f32>, dl: vec3<f32>) -> f32 {
    let sc = env.shadow_vp * vec4<f32>(wp + n * (env.shadow_params.z * 1.4), 1.0);
    let suv = vec2<f32>(sc.x * 0.5 + 0.5, 0.5 - sc.y * 0.5);
    let d = sc.z / sc.w;
    let s = textureSampleCompare(shadow_tex, shadow_samp, suv, d);
    return select(
        select(1.0, s, env.shadow_params.x > 0.5),
        1.0,
        suv.x <= 0.0 || suv.x >= 1.0 || suv.y <= 0.0 || suv.y >= 1.0 || d <= 0.0 || d >= 1.0,
    );
}

fn apply_fog_fast(rgb: vec3<f32>, wp: vec3<f32>) -> vec3<f32> {
    let dens = env.fog_sky[0].w;
    if (dens <= 0.0) {
        return rgb;
    }
    let dist = length(wp);
    let fd = max(dist - env.fog_sky[1].x, 0.0);
    let hf = exp(-max(wp.y, 0.0) * max(env.fog_sky[1].y, 0.0));
    return mix(rgb, env.fog_sky[0].rgb, clamp(1.0 - exp(-dens * fd * hf), 0.0, 1.0));
}

@fragment
fn fs_main(in: VsOut, @builtin(front_facing) front: bool) -> GbufOut {
    let n = normalize(select(-in.world_n, in.world_n, front));
    let v = normalize(-in.world_pos);
    let albedo = in.albedo_op.rgb;
    let rough = in.pbr_params.x;
    let metal = in.pbr_params.y;
    let ao = in.pbr_params.z;

    // Lightweight base lighting: single sun diffuse + basic Blinn spec + single-tap shadow + flat ambient
    // (No multi-bounce GI, no IBL reflections, no procedural micro-normals, no 9-tap PCF!)
    var lit = vec3<f32>(0.0);
    if (env.dir_hemi[0].w > 0.5) {
        let dl = normalize(-env.dir_hemi[0].xyz);
        let ndl = max(dot(n, dl), 0.0);
        let sh = mix(0.26, 1.0, fast_shadow(in.world_pos, n, dl));
        let sun_rad = env.dir_hemi[1].rgb * env.dir_hemi[1].w;
        let h = normalize(v + dl);
        let spec_pow = mix(8.0, 64.0, 1.0 - rough);
        let spec = pow(max(dot(n, h), 0.0), spec_pow) * (0.04 + 0.14 * (1.0 - rough));
        lit = lit + (albedo * (1.0 - metal) / 3.14159265 + vec3<f32>(spec)) * sun_rad * (ndl * sh);
    }

    for (var i: u32 = 0u; i < 8u; i = i + 1u) {
        if (f32(i) >= env.dir_hemi[3].w) { break; }
        let lp = env.point_pos[i];
        let lc = env.point_color[i];
        let to_l = lp.xyz - in.world_pos;
        let d = length(to_l);
        let l = to_l / max(d, 1e-4);
        let ra = clamp(d / max(lp.w, 1e-3), 0.0, 1.0);
        let win = max(1.0 - ra * ra * ra * ra, 0.0);
        let att = (win * win) / (d * d + 1.0);
        let ndl = max(dot(n, l), 0.0);
        lit = lit + (albedo / 3.14159265) * lc.rgb * (lc.w * att * ndl * 0.72);
    }

    // Flat minimal ambient so raw base clearly lacks rich bounce GI & sky fill
    let flat_amb = (env.dir_hemi[2].rgb * 0.45 + env.dir_hemi[3].rgb * 0.55) * env.dir_hemi[2].w * 0.72 * albedo;
    let base_rgb = apply_fog_fast(lit + flat_amb + in.emissive, in.world_pos);

    // Exact screen-space UV motion vector (curr_uv - prev_uv)
    let curr_ndc = in.curr_clip.xy / max(abs(in.curr_clip.w), 1e-5);
    let prev_ndc = in.prev_clip.xy / max(abs(in.prev_clip.w), 1e-5);
    let curr_uv = vec2<f32>(curr_ndc.x * 0.5 + 0.5, 0.5 - curr_ndc.y * 0.5);
    let prev_uv = vec2<f32>(prev_ndc.x * 0.5 + 0.5, 0.5 - prev_ndc.y * 0.5);
    let motion = curr_uv - prev_uv;

    // Linear view-space depth in meters along camera forward axis (-cam_rot[2])
    let lin_depth = max(-dot(cam.cam_rot[2].xyz, in.world_pos), 0.05);
    // Surface class tag: 2.0 = terrain (large scale), 1.0 = character/prop
    let surf_class = select(1.0, 2.0, draw.params.w < 0.25);

    var out: GbufOut;
    out.base_color = vec4<f32>(base_rgb, in.albedo_op.a);
    out.normal_rough = vec4<f32>(n, rough);
    out.motion_depth = vec4<f32>(motion, lin_depth, surf_class);
    out.albedo_mat = vec4<f32>(sqrt(clamp(albedo, vec3<f32>(0.0), vec3<f32>(1.0))), ao);
    return out;
}
