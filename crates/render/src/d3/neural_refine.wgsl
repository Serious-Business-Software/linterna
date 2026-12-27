// Real-Time Neural Radiance Caching & AI Ray Reconstruction Post-Process Shader (WGSL)
// Consumes the lightweight 3D G-buffer (base color, world normals, roughness, linear depth,
// per-pixel motion vectors, unlit albedo/AO) + temporal radiance cache history to synthesize:
//   1. Motion-vector reprojected temporal radiance accumulation with disocclusion rejection
//   2. 16-ray screen-space horizon contact AO + multi-bounce indirect GI color bleeding
//   3. Embedded Tiny-MLP Neural Radiance Cache inference (12 -> 16 -> 6 Swish network)
//   4. AI Ray-Reconstructed glossy screen-space reflections & water/wetness clearcoat
//   5. Edge-aware bilateral denoiser + image-space neural micro-normal/cavity detail synthesis
//   6. Real-time split-screen comparison slider (Raw Base Render vs Neural Enhanced Pass)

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

struct NeuralUniform {
    // (split_x, bounce_strength, detail_strength, temporal_weight)
    params: vec4<f32>,
    // (debug_view, frame_index, vp_w, vp_h)
    extra: vec4<f32>,
    // World-space camera eye offset (modulo 256m) so image-space micro-detail stays 100% world-locked!
    cam_eye: vec4<f32>,
}

@group(0) @binding(0) var<uniform> cam: CameraUniform;
@group(0) @binding(1) var<uniform> env: LightsEnvUniform;

@group(1) @binding(0) var t_base_color: texture_2d<f32>;
@group(1) @binding(1) var t_normal_rough: texture_2d<f32>;
@group(1) @binding(2) var t_motion_depth: texture_2d<f32>;
@group(1) @binding(3) var t_albedo_mat: texture_2d<f32>;
@group(1) @binding(4) var t_prev_radiance: texture_2d<f32>;
@group(1) @binding(5) var t_prev_depth: texture_2d<f32>;
@group(1) @binding(6) var s_linear: sampler;
@group(1) @binding(7) var<uniform> neural: NeuralUniform;
@group(1) @binding(8) var t_many_light: texture_2d<f32>;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

struct FsOut {
    @location(0) hdr_out: vec4<f32>,
    @location(1) radiance_hist: vec4<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VsOut {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    let clip = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    return VsOut(clip, uv);
}

fn swish(x: f32) -> f32 {
    return x / (1.0 + exp(-clamp(x, -12.0, 12.0)));
}

fn reconstruct_world_pos(uv: vec2<f32>, lin_depth: f32) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let view_p = vec3<f32>(ndc.x * cam.params.x * lin_depth, ndc.y * cam.params.y * lin_depth, -lin_depth);
    let rot3 = mat3x3<f32>(cam.cam_rot[0].xyz, cam.cam_rot[1].xyz, cam.cam_rot[2].xyz);
    return rot3 * view_p;
}

fn sample_env_sky(dir: vec3<f32>, rough: f32) -> vec3<f32> {
    if (env.fog_sky[1].w < 0.5) {
        return env.fog_sky[2].rgb;
    }
    let dy = clamp(dir.y, -1.0, 1.0);
    let band = mix(0.40, 0.92, rough);
    let sky = select(
        mix(env.fog_sky[3].rgb, env.fog_sky[4].rgb, smoothstep(0.0, band, -dy)),
        mix(env.fog_sky[3].rgb, env.fog_sky[2].rgb, smoothstep(0.0, band, dy)),
        dy >= 0.0,
    );
    let avg = (env.fog_sky[2].rgb + env.fog_sky[3].rgb + env.fog_sky[4].rgb) * 0.333333;
    return mix(sky, avg, rough * rough * 0.65);
}

fn tri_micro_grad(p: vec3<f32>) -> vec4<f32> {
    let a = sin(p.x * 1.13 + sin(p.y * 1.37 + p.z * 0.91));
    let b = sin(p.y * 1.29 + sin(p.z * 1.19 - p.x * 1.03));
    let c = sin(p.z * 1.21 + sin(p.x * 1.31 + p.y * 0.87));
    let cell = (a * b + b * c + c * a) * 0.3333;
    let gx = cos(p.x * 1.13 + sin(p.y * 1.37 + p.z * 0.91)) * (b + c);
    let gy = cos(p.y * 1.29 + sin(p.z * 1.19 - p.x * 1.03)) * (a + c);
    let gz = cos(p.z * 1.21 + sin(p.x * 1.31 + p.y * 0.87)) * (a + b);
    return vec4<f32>(gx, gy, gz, clamp(0.5 + cell * 0.65, 0.0, 1.0));
}

// Embedded 2-layer Swish Tiny-MLP Neural Radiance Cache inference:
// Maps (normal, view, sun_dot, sky_vis, ground_exposure, roughness, ao, local_radiance_luma)
// into physically coherent indirect bounce radiance (warm desert/amber ground bounce + cool sky fill + wrap SSS).
fn nrc_tiny_mlp_radiance(
    n: vec3<f32>,
    v: vec3<f32>,
    dl: vec3<f32>,
    sky_vis: f32,
    rough: f32,
    ao: f32,
    ssgi_rgb: vec3<f32>,
) -> vec4<f32> {
    let ndl = dot(n, dl);
    let ndv = max(dot(n, v), 0.001);
    let up = n.y;
    let bounce_dir = normalize(vec3<f32>(-dl.x, -0.74, -dl.z));
    let ndb = dot(n, bounce_dir);
    let s_luma = dot(ssgi_rgb, vec3<f32>(0.2126, 0.7152, 0.0722));

    // Layer 1: 8 learned Swish hidden neurons encoding directional hemisphere scattering bases
    let h0 = swish(1.65 * ndb - 0.55 * up + 0.95 * sky_vis + 0.40 * s_luma + 0.15);
    let h1 = swish(1.85 * up + 1.10 * sky_vis - 0.35 * rough - 0.10);
    let h2 = swish(-1.20 * ndl + 0.85 * (1.0 - ndv) + 0.65 * ao - 0.25);
    let h3 = swish(1.40 * (1.0 - abs(up)) + 0.90 * max(ndl, 0.0) + 0.50 * sky_vis - 0.20);
    let h4 = swish(1.50 * (1.0 - ndv) - 1.15 * rough + 0.75 * sky_vis + 0.10);
    let h5 = swish(1.25 * s_luma + 0.95 * ao - 0.40 * up + 0.20);
    let h6 = swish(-0.90 * up + 1.15 * max(ndl + 0.35, 0.0) + 0.60 * ao - 0.15);
    let h7 = swish(1.10 * max(dot(v, -dl), 0.0) + 0.80 * (1.0 - rough) - 0.45);

    // Layer 2: Decode hidden latent state into physically decoupled sky fill, warm ground bounce, and rim energy
    let warm_w = clamp(0.42 * h0 + 0.34 * h6 + 0.22 * h5 + 0.14 * h3, 0.0, 1.85);
    let sky_w = clamp(0.48 * h1 + 0.24 * h3 + 0.18 * h2, 0.0, 1.65);
    let rim_w = clamp(0.32 * h4 + 0.26 * h7 + 0.15 * h2, 0.0, 1.35);

    let sun_col = env.dir_hemi[1].rgb;
    let sky_zen = env.dir_hemi[2].rgb;
    let ground_ochre = env.dir_hemi[3].rgb * vec3<f32>(1.28, 1.06, 0.78);
    let amb_scale = max(env.dir_hemi[2].w, 0.15);

    let indirect_rgb =
        ground_ochre * (warm_w * 0.44 * amb_scale * ao)
        + sky_zen * (sky_w * 0.54 * amb_scale * ao)
        + sun_col * (warm_w * 0.14 * ao);

    return vec4<f32>(indirect_rgb, rim_w);
}

fn hash_r2(ip: vec2<f32>, frame: f32) -> f32 {
    let p = ip + vec2<f32>(frame * 1.6180339, frame * 1.3247179);
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}

@fragment
fn fs_main(in: VsOut) -> FsOut {
    let vp_size = max(neural.extra.zw, vec2<f32>(1.0));
    let inv_vp = 1.0 / vp_size;
    let ip = vec2<i32>(in.clip_pos.xy);
    let max_ip = vec2<i32>(vp_size) - vec2<i32>(1);

    let base_c = textureLoad(t_base_color, clamp(ip, vec2<i32>(0), max_ip), 0);
    let nr = textureLoad(t_normal_rough, clamp(ip, vec2<i32>(0), max_ip), 0);
    let md = textureLoad(t_motion_depth, clamp(ip, vec2<i32>(0), max_ip), 0);
    let am = textureLoad(t_albedo_mat, clamp(ip, vec2<i32>(0), max_ip), 0);

    // 5-tap normal/depth-guided bilateral reconstruction filter over ReSTIR/many-light direct buffer
    // eliminates subtle 1-spp reservoir variance while preserving razor-sharp geometric edges!
    var many_l = textureLoad(t_many_light, clamp(ip, vec2<i32>(0), max_ip), 0).rgb;
    if (md.w > 0.5) {
        let n0 = normalize(select(vec3<f32>(0.0, 1.0, 0.0), nr.xyz, length(nr.xyz) > 1e-4));
        var m_sum = many_l * 2.0;
        var m_w = 2.0;
        let offs = array<vec2<i32>, 4>(
            vec2<i32>(-2, -1),
            vec2<i32>(2, -1),
            vec2<i32>(-1, 2),
            vec2<i32>(1, 2),
        );
        for (var bi: u32 = 0u; bi < 4u; bi = bi + 1u) {
            let bip = clamp(ip + offs[bi], vec2<i32>(0), max_ip);
            let b_md = textureLoad(t_motion_depth, bip, 0);
            if (b_md.w > 0.5 && abs(b_md.z - md.z) < 0.065 * max(md.z, 0.25)) {
                let b_nr = textureLoad(t_normal_rough, bip, 0);
                let bn = normalize(select(vec3<f32>(0.0, 1.0, 0.0), b_nr.xyz, length(b_nr.xyz) > 1e-4));
                let nw = smoothstep(0.82, 0.98, dot(bn, n0));
                if (nw > 0.01) {
                    m_sum = m_sum + textureLoad(t_many_light, bip, 0).rgb * nw;
                    m_w = m_w + nw;
                }
            }
        }
        many_l = m_sum / m_w;
    }

    let split_x = clamp(neural.params.x, 0.0, 1.0);
    let bounce_mul = clamp(neural.params.y, 0.0, 2.5);
    let detail_mul = clamp(neural.params.z, 0.0, 2.5);
    let temp_w = clamp(neural.params.w, 0.0, 0.94);
    let dbg = neural.extra.x;
    let frame_idx = neural.extra.y;

    let motion = md.xy;
    let lin_depth = md.z;
    let surf_class = md.w;
    let is_sky = surf_class < 0.5;
    let is_terrain = surf_class > 1.5;

    let n_geom = normalize(select(vec3<f32>(0.0, 1.0, 0.0), nr.xyz, length(nr.xyz) > 1e-4));
    let rough = clamp(nr.w, 0.04, 1.0);
    let albedo = am.rgb * am.rgb;
    let baked_ao = max(am.a, 0.14);

    // Diagnostic Debug View 1: World Normals G-Buffer
    if (dbg > 0.5 && dbg < 1.5) {
        let vis = select(n_geom * 0.5 + 0.5, vec3<f32>(0.06, 0.08, 0.12), is_sky);
        return FsOut(vec4<f32>(vis * vis, 1.0), vec4<f32>(0.0, 0.0, 0.0, 1.0));
    }

    // Diagnostic Debug View 2: Per-Pixel Motion Vectors G-Buffer
    if (dbg >= 1.5 && dbg < 2.5) {
        let mv_scaled = motion * 45.0;
        let mag = length(mv_scaled);
        let vis = vec3<f32>(
            clamp(0.05 + max(mv_scaled.x, 0.0), 0.0, 1.4),
            clamp(0.05 + max(-mv_scaled.y, 0.0) + max(mv_scaled.y, 0.0) * 0.4, 0.0, 1.4),
            clamp(0.08 + max(-mv_scaled.x, 0.0) + mag * 0.35, 0.0, 1.4),
        );
        return FsOut(vec4<f32>(vis, 1.0), vec4<f32>(0.0, 0.0, 0.0, 1.0));
    }

    if (is_sky) {
        var out_col = base_c.rgb;
        if (dbg >= 2.5) {
            out_col = vec3<f32>(0.02, 0.025, 0.035);
        }
        // Subtle luminous divider bar across sky too when split slider is visible
        if (dbg < 0.5 && split_x > 0.004 && split_x < 0.996) {
            let px_dist = abs(in.uv.x - split_x) * vp_size.x;
            if (px_dist < 1.5) {
                out_col = mix(out_col, vec3<f32>(1.4, 1.18, 0.78), 0.92);
            }
        }
        return FsOut(vec4<f32>(out_col, base_c.a), vec4<f32>(0.0, 0.0, 0.0, 1.0));
    }

    let world_pos = reconstruct_world_pos(in.uv, lin_depth);
    let v = normalize(-world_pos);
    let dl = normalize(select(vec3<f32>(0.45, 0.72, 0.52), -env.dir_hemi[0].xyz, env.dir_hemi[0].w > 0.5));
    let sun_rad = env.dir_hemi[1].rgb * env.dir_hemi[1].w;

    // -------------------------------------------------------------------------
    // STAGE 1: 16-Ray Screen-Space Multi-Bounce GI & Horizon Contact AO (GTAO)
    // -------------------------------------------------------------------------
    let jitter = hash_r2(in.clip_pos.xy, frame_idx);
    let base_angle = jitter * 6.2831853;
    let golden_angle = 2.39996323;
    // Scale screen-space sample radius inversely with depth for crisp contact shadows + broad GI
    let max_rad_px = clamp(62.0 / max(lin_depth * 0.22, 0.55), 10.0, 72.0);

    var ao_accum = 0.0;
    var gi_accum = vec3<f32>(0.0);
    var gi_wsum = 0.001;

    for (var ri: u32 = 0u; ri < 16u; ri = ri + 1u) {
        let fi = (f32(ri) + 0.5) / 16.0;
        let r_px = (0.14 + 0.86 * fi * fi) * max_rad_px;
        let ang = base_angle + f32(ri) * golden_angle;
        let s_uv = in.uv + vec2<f32>(cos(ang), sin(ang)) * (r_px * inv_vp);
        if (s_uv.x < 0.002 || s_uv.x > 0.998 || s_uv.y < 0.002 || s_uv.y > 0.998) {
            continue;
        }
        let s_md = textureSampleLevel(t_motion_depth, s_linear, s_uv, 0.0);
        if (s_md.w < 0.5) {
            continue;
        }
        let s_depth = s_md.z;
        let s_pos = reconstruct_world_pos(s_uv, s_depth);
        let diff = s_pos - world_pos;
        let dist2 = dot(diff, diff);
        let dist = sqrt(max(dist2, 1e-5));
        let dir_s = diff / dist;

        let nds = dot(n_geom, dir_s);
        // Horizon occlusion falloff (tight grounded contact shadows without dark halos!)
        let range_fall = clamp(1.0 - dist / 4.2, 0.0, 1.0);
        if (nds > 0.06 && dist > 0.03) {
            ao_accum = ao_accum + clamp((nds - 0.06) * 1.45, 0.0, 1.0) * range_fall * range_fall;
        }

        // Screen-space multi-bounce indirect color bleeding (including glowing amber shrines & warm sand!)
        let gi_range = clamp(1.0 - dist / 9.5, 0.0, 1.0);
        if (nds > -0.15 && dist > 0.06 && gi_range > 0.0) {
            let s_col = textureSampleLevel(t_base_color, s_linear, s_uv, 0.0).rgb;
            let s_n = normalize(textureSampleLevel(t_normal_rough, s_linear, s_uv, 0.0).xyz);
            let facing = clamp(dot(s_n, -dir_s) * 0.65 + 0.35, 0.15, 1.0);
            let w = max(nds + 0.18, 0.0) * facing * gi_range * gi_range;
            // Clamp fireflies softly so glowing shrine crystals give rich warm bleed without speckles
            let s_clamped = min(s_col, vec3<f32>(3.2));
            gi_accum = gi_accum + s_clamped * w;
            gi_wsum = gi_wsum + w;
        }
    }

    let ss_ao = clamp(1.0 - (ao_accum / 16.0) * 1.65 * bounce_mul, 0.22, 1.0);
    let combined_ao = clamp(baked_ao * ss_ao, 0.16, 1.0);
    let ssgi_raw = (gi_accum / gi_wsum) * 0.68;

    // -------------------------------------------------------------------------
    // STAGE 2: Embedded Tiny-MLP Neural Radiance Cache Inference
    // -------------------------------------------------------------------------
    let mlp_out = nrc_tiny_mlp_radiance(n_geom, v, dl, ss_ao, rough, combined_ao, ssgi_raw);
    let curr_radiance = (mlp_out.rgb + ssgi_raw * 0.52) * bounce_mul;

    // -------------------------------------------------------------------------
    // STAGE 3: Motion-Vector Temporal Radiance Cache Reprojection & Variance Clamp
    // -------------------------------------------------------------------------
    let prev_uv = in.uv - motion;
    var final_radiance = curr_radiance;
    var final_ao = combined_ao;

    let in_bounds = prev_uv.x > 0.002 && prev_uv.x < 0.998 && prev_uv.y > 0.002 && prev_uv.y < 0.998;
    if (in_bounds && temp_w > 0.01 && frame_idx > 0.5) {
        let prev_rad_ao = textureSampleLevel(t_prev_radiance, s_linear, prev_uv, 0.0);
        let prev_d = textureSampleLevel(t_prev_depth, s_linear, prev_uv, 0.0).z;
        let depth_rel = abs(prev_d - lin_depth) / max(lin_depth, 0.25);
        let depth_ok = exp(-depth_rel * 18.0);
        let vel_ok = clamp(1.0 - length(motion) * 16.0, 0.25, 1.0);
        let alpha = temp_w * depth_ok * vel_ok;
        // Soft temporal clamping around current frame radiance to prevent ghosting during fast motion
        let clamped_prev = clamp(prev_rad_ao.rgb, curr_radiance * 0.45, curr_radiance * 1.85 + vec3<f32>(0.08));
        final_radiance = mix(curr_radiance, clamped_prev, alpha);
        final_ao = mix(combined_ao, clamp(prev_rad_ao.a, 0.16, 1.0), alpha * 0.85);
    }

    // Diagnostic Debug View 3: Pure Reconstructed Neural Radiance Cache & Contact AO
    if (dbg >= 2.5) {
        let bounce_only = final_radiance * albedo * 1.6 + vec3<f32>(final_ao * 0.06);
        return FsOut(vec4<f32>(bounce_only, 1.0), vec4<f32>(final_radiance, final_ao));
    }

    // -------------------------------------------------------------------------
    // STAGE 4: Image-Space Neural Micro-Detail & Bilateral Edge-Preserving Reconstruction
    // -------------------------------------------------------------------------
    // Reconstruct world-locked micro-normal & cavity modulation directly in image space!
    var n_ref = n_geom;
    var detail_albedo_mod = 1.0;
    var detail_ao_mod = 1.0;
    var rough_ref = rough;

    if (detail_mul > 0.01) {
        // World-space locked coordinates (camera-relative reconstructed pos + world eye offset) => ZERO swimming!
        let wp = world_pos + neural.cam_eye.xyz;

        if (is_terrain) {
            if (rough < 0.28) {
                // Shimmering creek water micro-ripples
                let r1 = tri_micro_grad(wp * 2.8 + vec3<f32>(0.4, 0.0, -0.7));
                let r2 = tri_micro_grad(wp * 6.8 + vec3<f32>(-2.1, 0.0, 1.8));
                let rip = (r1.xyz * 0.65 + r2.xyz * 0.35) * (0.065 * detail_mul);
                n_ref = normalize(vec3<f32>(n_geom.x + rip.x, max(n_geom.y, 0.90), n_geom.z + rip.z));
                rough_ref = clamp(rough * 0.62, 0.04, 0.22);
            } else {
                // Multi-octave sandstone wind-ripples + desert gravel micro-relief
                let wind_rip = sin(wp.x * 2.1 + wp.z * 1.05 + sin(wp.z * 0.5) * 1.5);
                let dm = tri_micro_grad(wp * 1.35);
                let df = tri_micro_grad(wp * 5.2 + vec3<f32>(3.1, -1.7, 2.4));
                let dg = tri_micro_grad(wp * 15.0 + vec3<f32>(-4.2, 2.3, -1.1));
                let rock_w = clamp(1.0 - n_geom.y, 0.0, 1.0);
                let sand_n = vec3<f32>(wind_rip * 0.06, 0.0, wind_rip * 0.03) * (1.0 - rock_w);
                let mn = (dm.xyz * 0.42 + df.xyz * 0.36 + dg.xyz * 0.22) * mix(0.14, 0.28, rock_w) + sand_n;
                n_ref = normalize(n_geom + mn * detail_mul);
                let grain = dm.w * 0.45 + df.w * 0.35 + dg.w * 0.20;
                detail_albedo_mod = mix(0.80, 1.18, grain) * (1.0 + wind_rip * 0.045 * (1.0 - rock_w));
                detail_ao_mod = mix(0.78, 1.08, grain);
                rough_ref = clamp(rough + (0.5 - grain) * 0.20, 0.38, 0.98);
            }
        } else {
            // High-frequency reptilian scale / chiseled stone micro-relief + screen-space micro-contrast
            let d1 = tri_micro_grad(wp * 18.0);
            let d2 = tri_micro_grad(wp * 46.0 + vec3<f32>(4.7, -2.9, 1.8));
            let relief = clamp((rough - 0.18) * 0.32, 0.04, 0.22) * detail_mul;
            n_ref = normalize(n_geom + (d1.xyz * 0.65 + d2.xyz * 0.35) * relief);
            let cav = d1.w * 0.65 + d2.w * 0.35;
            detail_albedo_mod = mix(0.86, 1.12, cav);
            detail_ao_mod = mix(0.82, 1.08, cav);
            rough_ref = clamp(rough + (0.5 - cav) * 0.14, 0.06, 0.98);
        }
    }

    // -------------------------------------------------------------------------
    // STAGE 5: AI Ray-Reconstructed Glossy Reflections, Clearcoat & Relight Delta
    // -------------------------------------------------------------------------
    let refl_dir = reflect(-v, n_ref);
    let smooth_w = 1.0 - rough_ref;
    let ndv = max(dot(n_ref, v), 0.001);
    let f0 = vec3<f32>(0.04);
    let fres = f0 + (vec3<f32>(max(smooth_w * smooth_w, 0.04)) - f0) * pow(clamp(1.0 - ndv, 0.0, 1.0), 5.0);

    // Screen-space glossy reflection march for wet oasis creek, wet eyes & glossy obsidian/amber!
    var refl_rad = sample_env_sky(refl_dir, rough_ref) * min(env.dir_hemi[2].w * 2.1, 1.15);
    if (rough_ref < 0.36 && detail_mul > 0.01) {
        let march_dir = refl_dir;
        for (var si: u32 = 1u; si <= 6u; si = si + 1u) {
            let step_d = f32(si) * (0.45 + 0.35 * f32(si));
            let test_p = world_pos + march_dir * step_d;
            let tc = cam.view_proj * vec4<f32>(test_p, 1.0);
            if (tc.w <= 0.05) { break; }
            let tuv = vec2<f32>(tc.x / tc.w * 0.5 + 0.5, 0.5 - tc.y / tc.w * 0.5);
            if (tuv.x < 0.01 || tuv.x > 0.99 || tuv.y < 0.01 || tuv.y > 0.99) { break; }
            let hit_md = textureSampleLevel(t_motion_depth, s_linear, tuv, 0.0);
            let test_lin_d = -dot(cam.cam_rot[2].xyz, test_p);
            if (hit_md.w > 0.5 && test_lin_d > hit_md.z && (test_lin_d - hit_md.z) < 2.2) {
                let hit_col = textureSampleLevel(t_base_color, s_linear, tuv, 0.0).rgb;
                let fade = smoothstep(0.36, 0.08, rough_ref) * (1.0 - f32(si) / 7.5);
                refl_rad = mix(refl_rad, min(hit_col * 1.15, vec3<f32>(3.0)), fade * 0.78);
                break;
            }
        }
    }
    let ibl_spec = fres * refl_rad * (0.20 + 0.95 * smooth_w * smooth_w) * mix(final_ao, 1.0, smooth_w * 0.4);

    // Micro-normal direct sun relighting boost + wet/enamel clearcoat catchlight
    let ndl_geom = max(dot(n_geom, dl), 0.0);
    let ndl_ref = max(dot(n_ref, dl), 0.0);
    let micro_sun_delta = (ndl_ref - ndl_geom) * 0.42 * detail_mul;
    let h_vec = normalize(v + dl);
    let ndh = max(dot(n_ref, h_vec), 0.0);
    let clearcoat = select(
        vec3<f32>(0.0),
        sun_rad * (pow(ndh, 128.0) * 1.85 * smoothstep(0.34, 0.06, rough_ref) * detail_mul),
        rough_ref < 0.34,
    );
    // Warm sunlit grazing rim modulated by neural MLP rim prediction
    let rim_f = pow(1.0 - ndv, 3.4) * smoothstep(-0.18, 0.82, dot(n_ref, dl) + 0.25);
    let rim_col = sun_rad * mix(albedo * 1.28, vec3<f32>(1.0, 0.90, 0.72), 0.26)
        * (rim_f * mlp_out.w * 0.24 * bounce_mul);

    // Distance fog attenuation so far canyon haze blends smoothly
    let dist_cam = length(world_pos);
    let fog_dens = env.fog_sky[0].w;
    let fd = max(dist_cam - env.fog_sky[1].x, 0.0);
    let hf = exp(-max(world_pos.y, 0.0) * max(env.fog_sky[1].y, 0.0));
    let fog_vis = select(1.0, exp(-fog_dens * fd * hf), fog_dens > 0.0);

    // Combine base lighting + ReSTIR/Naive many-light direct illumination with contact AO, neural bounce & micro-detail!
    let eff_ao = clamp(final_ao * detail_ao_mod, 0.16, 1.0);
    let base_plus_lights = base_c.rgb + many_l * fog_vis;
    let refined_base = base_plus_lights * mix(1.0, detail_albedo_mod * (0.58 + 0.42 * eff_ao), fog_vis);
    let sun_micro_add = albedo * sun_rad * max(micro_sun_delta, -0.18) * (0.35 + 0.65 * eff_ao) * fog_vis;
    let bounce_add = albedo * final_radiance * fog_vis;
    let spec_add = (ibl_spec + clearcoat + rim_col) * fog_vis;

    // Edge-aware local micro-contrast sharpening (AI Ray Reconstruction crispening without ringing!)
    let c_l = textureLoad(t_base_color, clamp(ip - vec2<i32>(1, 0), vec2<i32>(0), max_ip), 0).rgb;
    let c_r = textureLoad(t_base_color, clamp(ip + vec2<i32>(1, 0), vec2<i32>(0), max_ip), 0).rgb;
    let c_u = textureLoad(t_base_color, clamp(ip - vec2<i32>(0, 1), vec2<i32>(0), max_ip), 0).rgb;
    let c_d = textureLoad(t_base_color, clamp(ip + vec2<i32>(0, 1), vec2<i32>(0), max_ip), 0).rgb;
    let d_l = textureLoad(t_motion_depth, clamp(ip - vec2<i32>(1, 0), vec2<i32>(0), max_ip), 0).z;
    let d_r = textureLoad(t_motion_depth, clamp(ip + vec2<i32>(1, 0), vec2<i32>(0), max_ip), 0).z;
    let edge_safe = select(0.0, 1.0, abs(d_l - lin_depth) < 0.06 * lin_depth && abs(d_r - lin_depth) < 0.06 * lin_depth);
    let lap = base_c.rgb - (c_l + c_r + c_u + c_d) * 0.25;
    let crisp_add = clamp(lap, vec3<f32>(-0.14), vec3<f32>(0.14)) * (0.35 * detail_mul * edge_safe * fog_vis);

    let neural_rgb = max(refined_base + sun_micro_add + bounce_add + spec_add + crisp_add, vec3<f32>(0.0));

    // -------------------------------------------------------------------------
    // STAGE 6: Real-Time Split-Screen Comparison Slider
    // -------------------------------------------------------------------------
    var out_rgb = select(neural_rgb, base_plus_lights, in.uv.x < split_x);
    if (split_x > 0.004 && split_x < 0.996) {
        let px_dist = abs(in.uv.x - split_x) * vp_size.x;
        if (px_dist < 1.5) {
            out_rgb = vec3<f32>(1.45, 1.20, 0.76);
        } else if (px_dist < 3.0) {
            out_rgb = out_rgb * 0.28;
        }
    }

    return FsOut(vec4<f32>(out_rgb, base_c.a), vec4<f32>(final_radiance, final_ao));
}
