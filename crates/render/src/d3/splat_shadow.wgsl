struct CameraUniform {
    view_proj: mat4x4<f32>,
    cam_rot: mat4x4<f32>,
    params: vec4<f32>,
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
    params: vec4<f32>,
}

struct SkinUniform {
    bones: array<vec4<f32>, 192>,
}

struct GpuSplat {
    pos_soft: vec4<f32>,
    scale_em: vec4<f32>,
    rot: vec4<f32>,
    pbr_skin: vec4<u32>,
}

@group(0) @binding(0) var<uniform> cam: CameraUniform;
@group(0) @binding(1) var<uniform> env: LightsEnvUniform;
@group(1) @binding(0) var<uniform> draw: SplatDrawUniform;
@group(1) @binding(1) var<uniform> skin: SkinUniform;
@group(2) @binding(0) var<storage, read> splats: array<GpuSplat>;

struct ShadowOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
    @location(1) opacity: f32,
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
fn vs_shadow(
    @builtin(vertex_index) vi: u32,
    @location(0) splat_index: u32,
) -> ShadowOut {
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
    let total_lin = model_lin * skin_lin;
    let r_local = quat_to_mat3(sp.rot);
    let s = max(sp.scale_em.xyz * draw.params.x, vec3<f32>(0.0004));

    let m0 = total_lin * (r_local[0] * s.x);
    let m1 = total_lin * (r_local[1] * s.y);
    let m2 = total_lin * (r_local[2] * s.z);

    // Orthographic sun shadow projection of ellipsoid basis vectors directly into shadow NDC
    let p0 = (env.shadow_vp * vec4<f32>(m0, 0.0)).xy;
    let p1 = (env.shadow_vp * vec4<f32>(m1, 0.0)).xy;
    let p2 = (env.shadow_vp * vec4<f32>(m2, 0.0)).xy;

    let cov_a = p0.x * p0.x + p1.x * p1.x + p2.x * p2.x + 1e-7;
    let cov_b = p0.x * p0.y + p1.x * p1.y + p2.x * p2.y;
    let cov_c = p0.y * p0.y + p1.y * p1.y + p2.y * p2.y + 1e-7;

    let mid = 0.5 * (cov_a + cov_c);
    let hdiff = 0.5 * (cov_a - cov_c);
    let disc = sqrt(max(0.0, hdiff * hdiff + cov_b * cov_b));
    let lam1 = max(1e-7, mid + disc);
    let lam2 = max(1e-7, mid - disc);

    var major: vec2<f32>;
    if (abs(cov_b) > 1e-8) {
        major = normalize(vec2<f32>(lam1 - cov_c, cov_b));
    } else if (cov_a >= cov_c) {
        major = vec2<f32>(1.0, 0.0);
    } else {
        major = vec2<f32>(0.0, 1.0);
    }
    let minor = vec2<f32>(-major.y, major.x);

    let r1 = min(2.0 * sqrt(lam1), 0.15);
    let r2 = min(2.0 * sqrt(lam2), 0.15);

    let center_sc = env.shadow_vp * vec4<f32>(world_pos, 1.0);
    let ndc_off = major * (corner.x * r1) + minor * (corner.y * r2);

    var out: ShadowOut;
    out.clip_pos = vec4<f32>(center_sc.xy + ndc_off * center_sc.w, center_sc.z, center_sc.w);
    out.local_uv = corner;
    out.opacity = unorm_byte(sp.pbr_skin.x >> 24u) * draw.tint.a;
    return out;
}

@fragment
fn fs_shadow(in: ShadowOut) {
    if (dot(in.local_uv, in.local_uv) > 1.0 || in.opacity < 0.35) {
        discard;
    }
}
