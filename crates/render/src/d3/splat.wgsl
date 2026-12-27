struct CameraUniform {
    view_proj: mat4x4<f32>,
    cam_rot: mat4x4<f32>,
    params: vec4<f32>, // (inv_p00, inv_p11, vp_w, vp_h)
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

struct SplatDrawUniform {
    model: mat4x4<f32>,
    normal_cols: array<vec4<f32>, 3>,
    tint: vec4<f32>,
    params: vec4<f32>, // (scale_mul, softness_mul, mode: 0=PBR 1=Unlit 2=Points, has_skin)
}

struct SkinUniform {
    bones: array<vec4<f32>, 192>, // 64 bones * 3 rows (3x4 row-major affine matrices)
}

struct GpuSplat {
    pos_soft: vec4<f32>,   // (px, py, pz, softness)
    scale_em: vec4<f32>,   // (sx, sy, sz, emissive_strength)
    rot: vec4<f32>,        // (qx, qy, qz, qw), local +Z is surface normal
    pbr_skin: vec4<u32>,   // [0]=rgba8, [1]=rough|metal|ao|flags, [2]=b0|b1|w0|w1, [3]=em_rgb|sss
}

@group(0) @binding(0) var<uniform> cam: CameraUniform;
@group(0) @binding(1) var<uniform> env: LightsEnvUniform;
@group(1) @binding(0) var<uniform> draw: SplatDrawUniform;
@group(1) @binding(1) var<uniform> skin: SkinUniform;
@group(2) @binding(0) var shadow_tex: texture_depth_2d;
@group(2) @binding(1) var shadow_samp: sampler_comparison;
@group(3) @binding(0) var<storage, read> splats: array<GpuSplat>;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_n: vec3<f32>,
    @location(2) albedo_op: vec4<f32>,
    @location(3) pbr_params: vec4<f32>, // (roughness, metallic, ao, softness)
    @location(4) emissive_sss: vec4<f32>, // (em_r, em_g, em_b, sss)
    @location(5) gauss_coord: vec2<f32>,
    @location(6) corner: vec2<f32>,
}

fn srgb_byte(v: u32) -> f32 {
    let c = f32(v & 255u) / 255.0;
    return c * (c * (c * 0.305306011 + 0.682171111) + 0.012522878);
}

fn unorm_byte(v: u32) -> f32 {
    return f32(v & 255u) / 255.0;
}

fn quat_to_mat3(q: vec4<f32>) -> mat3x3<f32> {
    let x = q.x;
    let y = q.y;
    let z = q.z;
    let w = q.w;
    let xx = x * x;
    let yy = y * y;
    let zz = z * z;
    let xy = x * y;
    let xz = x * z;
    let yz = y * z;
    let wx = w * x;
    let wy = w * y;
    let wz = w * z;
    return mat3x3<f32>(
        vec3<f32>(1.0 - 2.0 * (yy + zz), 2.0 * (xy + wz), 2.0 * (xz - wy)),
        vec3<f32>(2.0 * (xy - wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz + wx)),
        vec3<f32>(2.0 * (xz + wy), 2.0 * (yz - wx), 1.0 - 2.0 * (xx + yy)),
    );
}

fn bone_rows(bi: u32) -> array<vec4<f32>, 3> {
    let base = min(bi, 63u) * 3u;
    return array<vec4<f32>, 3>(skin.bones[base], skin.bones[base + 1u], skin.bones[base + 2u]);
}

@vertex
fn vs_main(
    @builtin(vertex_index) vi: u32,
    @location(0) splat_index: u32,
) -> VsOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let corner = corners[vi];
    let sp = splats[splat_index];

    // 1. Evaluate 2-bone LBS in object space (both center & 3x3 linear covariance/normal frame)
    var obj_pos = sp.pos_soft.xyz;
    var skin_lin = mat3x3<f32>(
        vec3<f32>(1.0, 0.0, 0.0),
        vec3<f32>(0.0, 1.0, 0.0),
        vec3<f32>(0.0, 0.0, 1.0),
    );

    if (draw.params.w > 0.5) {
        let bp = sp.pbr_skin.z;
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
        skin_lin = mat3x3<f32>(
            vec3<f32>(row0.x, row1.x, row2.x),
            vec3<f32>(row0.y, row1.y, row2.y),
            vec3<f32>(row0.z, row1.z, row2.z),
        );
    }

    let world_pos = (draw.model * vec4<f32>(obj_pos, 1.0)).xyz;
    let model_lin = mat3x3<f32>(draw.model[0].xyz, draw.model[1].xyz, draw.model[2].xyz);
    let norm_lin = mat3x3<f32>(draw.normal_cols[0].xyz, draw.normal_cols[1].xyz, draw.normal_cols[2].xyz);

    // Camera-relative view matrix is transpose(cam.cam_rot)
    let view_mat = transpose(mat3x3<f32>(cam.cam_rot[0].xyz, cam.cam_rot[1].xyz, cam.cam_rot[2].xyz));
    let view_pos = view_mat * world_pos;

    var out: VsOut;
    out.corner = corner;
    out.world_pos = world_pos;

    // Cull behind near plane (camera looks down -Z)
    if (view_pos.z >= -0.06) {
        out.clip_pos = vec4<f32>(0.0, 0.0, 2.0, 1.0);
        out.albedo_op = vec4<f32>(0.0);
        return out;
    }

    let rgba = sp.pbr_skin.x;
    let pbr = sp.pbr_skin.y;
    let em_pk = sp.pbr_skin.w;
    let albedo = vec3<f32>(srgb_byte(rgba), srgb_byte(rgba >> 8u), srgb_byte(rgba >> 16u)) * draw.tint.rgb;
    let opacity = unorm_byte(rgba >> 24u) * draw.tint.a;
    let rough = clamp(unorm_byte(pbr), 0.05, 1.0);
    let metal = unorm_byte(pbr >> 8u);
    let ao = max(unorm_byte(pbr >> 16u), 0.15);
    let em_col = vec3<f32>(srgb_byte(em_pk), srgb_byte(em_pk >> 8u), srgb_byte(em_pk >> 16u)) * sp.scale_em.w;
    let sss = unorm_byte(em_pk >> 24u);

    out.albedo_op = vec4<f32>(albedo, opacity);
    out.pbr_params = vec4<f32>(rough, metal, ao, sp.pos_soft.w);
    out.emissive_sss = vec4<f32>(em_col, sss);

    let r_local = quat_to_mat3(sp.rot);
    let local_n = skin_lin * r_local[2];
    let wn = norm_lin * local_n;
    out.world_n = normalize(select(vec3<f32>(0.0, 1.0, 0.0), wn, length(wn) > 1e-5));

    let clip_center = cam.view_proj * vec4<f32>(world_pos, 1.0);
    let vp_size = max(cam.params.zw, vec2<f32>(1.0));

    // Point Cloud inspection mode
    if (draw.params.z > 1.5) {
        let rad_px = 2.6;
        let ndc_off = (corner * rad_px * 2.0) / vp_size;
        out.clip_pos = vec4<f32>(clip_center.xy + ndc_off * clip_center.w, clip_center.z, clip_center.w);
        out.gauss_coord = corner * 3.0;
        return out;
    }

    // 2. Transform 3D ellipsoid covariance basis M = model_lin * skin_lin * R0 * diag(scale)
    let total_lin = model_lin * skin_lin;
    let s = max(sp.scale_em.xyz * draw.params.x, vec3<f32>(0.0004));
    let m0 = total_lin * (r_local[0] * s.x);
    let m1 = total_lin * (r_local[1] * s.y);
    let m2 = total_lin * (r_local[2] * s.z);

    let vm0 = view_mat * m0;
    let vm1 = view_mat * m1;
    let vm2 = view_mat * m2;

    // 3. Perspective EWA Jacobian projection to pixel-space 2x2 covariance
    let inv_p00 = max(abs(cam.params.x), 1e-4);
    let inv_p11 = max(abs(cam.params.y), 1e-4);
    let fx = 0.5 * vp_size.x / inv_p00;
    let fy = 0.5 * vp_size.y / inv_p11;

    let inv_z = 1.0 / view_pos.z; // negative
    let lim_x = 1.35 * inv_p00;
    let lim_y = 1.35 * inv_p11;
    let tx = clamp(view_pos.x * (-inv_z), -lim_x, lim_x) * (-view_pos.z);
    let ty = clamp(view_pos.y * (-inv_z), -lim_y, lim_y) * (-view_pos.z);
    let inv_z2 = inv_z * inv_z;

    let j0 = vec3<f32>(-fx * inv_z, 0.0, fx * tx * inv_z2);
    let j1 = vec3<f32>(0.0, -fy * inv_z, fy * ty * inv_z2);

    let p0 = vec2<f32>(dot(j0, vm0), dot(j1, vm0));
    let p1 = vec2<f32>(dot(j0, vm1), dot(j1, vm1));
    let p2 = vec2<f32>(dot(j0, vm2), dot(j1, vm2));

    let cov_a = p0.x * p0.x + p1.x * p1.x + p2.x * p2.x + 0.3;
    let cov_b = p0.x * p0.y + p1.x * p1.y + p2.x * p2.y;
    let cov_c = p0.y * p0.y + p1.y * p1.y + p2.y * p2.y + 0.3;

    let mid = 0.5 * (cov_a + cov_c);
    let hdiff = 0.5 * (cov_a - cov_c);
    let disc = sqrt(max(0.0, hdiff * hdiff + cov_b * cov_b));
    let lam1 = max(0.12, mid + disc);
    let lam2 = max(0.12, mid - disc);

    var major: vec2<f32>;
    if (abs(cov_b) > 1e-6) {
        major = normalize(vec2<f32>(lam1 - cov_c, cov_b));
    } else if (cov_a >= cov_c) {
        major = vec2<f32>(1.0, 0.0);
    } else {
        major = vec2<f32>(0.0, 1.0);
    }
    let minor = vec2<f32>(-major.y, major.x);

    let sigma = 3.0;
    let max_px = 260.0;
    let r1 = min(sigma * sqrt(lam1), max_px);
    let r2 = min(sigma * sqrt(lam2), max_px);

    let px_off = major * (corner.x * r1) + minor * (corner.y * r2);
    let ndc_off = (px_off * 2.0) / vp_size;

    out.clip_pos = vec4<f32>(clip_center.xy + ndc_off * clip_center.w, clip_center.z, clip_center.w);
    out.gauss_coord = corner * sigma;
    return out;
}

fn eval_light(
    n: vec3<f32>,
    v: vec3<f32>,
    l: vec3<f32>,
    rad: vec3<f32>,
    albedo: vec3<f32>,
    f0: vec3<f32>,
    rough: f32,
    metal: f32,
    sss: f32,
) -> vec3<f32> {
    let raw_ndl = dot(n, l);
    let ndl = max(raw_ndl, 0.0);
    var res = vec3<f32>(0.0);
    if (ndl > 0.0) {
        let h = normalize(v + l);
        let ndh = max(dot(n, h), 0.0);
        let a = rough * rough;
        let a2 = a * a;
        let k = ((rough + 1.0) * (rough + 1.0)) / 8.0;
        let ndv = max(dot(n, v), 0.001);
        let den = ndh * ndh * (a2 - 1.0) + 1.0;
        let ndf = a2 / (3.14159265 * den * den + 1e-6);
        let g = (ndv / (ndv * (1.0 - k) + k)) * (ndl / (ndl * (1.0 - k) + k));
        let fres = f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - max(dot(h, v), 0.0), 0.0, 1.0), 5.0);
        res = ((vec3<f32>(1.0) - fres) * (1.0 - metal) * albedo / 3.14159265 + (ndf * g * fres) / max(4.0 * ndv * ndl, 1e-4)) * rad * ndl;
    }
    if (sss > 0.01) {
        let wrap = clamp((raw_ndl + 0.45) / 1.45, 0.0, 1.0);
        let back = pow(clamp(dot(v, -l), 0.0, 1.0), 3.0) * 0.45;
        res = res + albedo * rad * sss * (wrap * 0.22 + back * 0.35);
    }
    return res;
}

fn sample_env_sky(dir: vec3<f32>, rough: f32) -> vec3<f32> {
    if (env.fog_sky[1].w < 0.5) {
        return env.fog_sky[2].rgb;
    }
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
    let sc = env.shadow_vp * vec4<f32>(wp + n * (env.shadow_params.z * (1.5 - max(dot(n, dl), 0.0))), 1.0);
    let suv = vec2<f32>(sc.x * 0.5 + 0.5, 0.5 - sc.y * 0.5);
    let d = sc.z / sc.w;
    let ts = env.shadow_params.y * 0.5;
    let pcf = 0.25 * (
        textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(-ts, -ts), d)
        + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(ts, -ts), d)
        + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(-ts, ts), d)
        + textureSampleCompare(shadow_tex, shadow_samp, suv + vec2<f32>(ts, ts), d)
    );
    return select(
        select(1.0, pcf, env.shadow_params.x > 0.5),
        1.0,
        suv.x <= 0.0 || suv.x >= 1.0 || suv.y <= 0.0 || suv.y >= 1.0 || d <= 0.0 || d >= 1.0,
    );
}

fn apply_fog(rgb: vec3<f32>, wp: vec3<f32>) -> vec3<f32> {
    let dens = env.fog_sky[0].w;
    if (dens <= 0.0) {
        return rgb;
    }
    let fd = max(length(wp) - env.fog_sky[1].x, 0.0);
    let hf = exp(-max(wp.y, 0.0) * max(env.fog_sky[1].y, 0.0));
    return mix(rgb, env.fog_sky[0].rgb, clamp(1.0 - exp(-dens * fd * hf), 0.0, 1.0));
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let albedo = in.albedo_op.rgb;
    let em = in.emissive_sss.rgb;

    // Point cloud center visualization mode
    if (draw.params.z > 1.5) {
        let d = length(in.corner);
        if (d > 1.0) { discard; }
        let edge = 1.0 - smoothstep(0.65, 1.0, d);
        return vec4<f32>(apply_fog(albedo + em, in.world_pos), in.albedo_op.a * edge);
    }

    let r2 = dot(in.gauss_coord, in.gauss_coord);
    if (r2 > 9.0) { discard; }

    let eff_soft = clamp(in.pbr_params.w * draw.params.y, 0.25, 3.0);
    let sharp = clamp(1.42 / eff_soft, 0.52, 2.9);
    let alpha = in.albedo_op.a * exp(-0.5 * pow(r2 * 0.62, sharp)) * smoothstep(9.0, 5.8, r2);
    if (alpha < 0.005) { discard; }

    // Unlit mode (raw albedo + emissive)
    if (draw.params.z > 0.5) {
        return vec4<f32>(apply_fog(albedo + em, in.world_pos), alpha);
    }

    // Relightable PBR-2DGS shading integrated with Linterna's sun, shadow map, point lights, IBL & fog
    let rough = in.pbr_params.x;
    let metal = in.pbr_params.y;
    let ao = in.pbr_params.z;
    let sss = in.emissive_sss.w;

    let v = normalize(-in.world_pos);
    var n = normalize(in.world_n);
    if (dot(n, v) < 0.0) {
        n = -n;
    }

    let f0 = mix(vec3<f32>(0.04), albedo, metal);
    var lit = vec3<f32>(0.0);

    let dl = normalize(-env.dir_hemi[0].xyz);
    if (env.dir_hemi[0].w > 0.5) {
        let sh = shadow_vis(in.world_pos, n, dl);
        lit = lit + eval_light(n, v, dl, env.dir_hemi[1].rgb * env.dir_hemi[1].w * sh, albedo, f0, rough, metal, sss);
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
        var att = (win * win) / (d * d + 1.0);
        if (env.spot_extra[i].y > 0.5) {
            let cd = dot(-l, normalize(env.spot_dir[i].xyz));
            att = att * clamp((cd - env.spot_extra[i].x) / max(env.spot_dir[i].w - env.spot_extra[i].x, 1e-4), 0.0, 1.0);
        }
        lit = lit + eval_light(n, v, l, lc.rgb * lc.w * att, albedo, f0, rough, metal, sss);
    }

    let hemi = mix(env.dir_hemi[3].rgb, env.dir_hemi[2].rgb, n.y * 0.5 + 0.5);
    let amb = hemi * env.dir_hemi[2].w * albedo * ao * (1.0 - metal * 0.72);
    let ibl = eval_ibl_spec(n, v, f0, rough, ao);

    return vec4<f32>(apply_fog(lit + amb + ibl + em, in.world_pos), alpha);
}
