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

struct NaniteDrawUniform {
    model: mat4x4<f32>,
    normal_cols: array<vec4<f32>, 3>,
    tint: vec4<f32>,
    params: vec4<f32>, // (mode: 0=PBR 1=ClusterColors 2=LodHeatmap, has_skin, instance_hash, micro_scale)
}

struct SkinUniform {
    bones: array<vec4<f32>, 192>, // 64 bones * 3 rows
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
    @location(6) cluster_meta: u32, // low16=cluster_id, bits16..23=lod_level, bits24..31=flags
    @location(7) micro_seed: u32,
}

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_n: vec3<f32>,
    @location(2) albedo_op: vec4<f32>,
    @location(3) pbr_params: vec4<f32>, // (rough, metal, ao, sss)
    @location(4) emissive: vec3<f32>,
    @location(5) local_pos: vec3<f32>,
    @location(6) @interpolate(flat) cluster_info: vec2<u32>, // (cluster_id, lod_level)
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

    var out: VsOut;
    out.clip_pos = cam.view_proj * vec4<f32>(world_pos, 1.0);
    out.world_pos = world_pos;
    out.world_n = normalize(select(vec3<f32>(0.0, 1.0, 0.0), wn, length(wn) > 1e-5));
    out.albedo_op = vec4<f32>(albedo, opacity);
    out.pbr_params = vec4<f32>(rough, metal, ao, sss);
    out.emissive = em_col;
    out.local_pos = v.pos;
    out.cluster_info = vec2<u32>(v.cluster_meta & 65535u, (v.cluster_meta >> 16u) & 255u);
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
        let back = pow(clamp(dot(v, -l), 0.0, 1.0), 3.0) * 0.42;
        res = res + albedo * rad * sss * (wrap * 0.20 + back * 0.30);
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
    let smooth_w = 1.0 - rough;
    let fres_r = f0 + (max(vec3<f32>(smooth_w * smooth_w), f0) - f0) * pow(clamp(1.0 - ndv, 0.0, 1.0), 5.0);
    let env_rad = sample_env_sky(r, rough) * min(env.dir_hemi[2].w * 1.8, 1.0);
    return fres_r * env_rad * (0.15 + 0.85 * smooth_w * smooth_w) * mix(ao, 1.0, smooth_w * 0.35);
}

fn shadow_vis(wp: vec3<f32>, n: vec3<f32>, dl: vec3<f32>) -> f32 {
    let sc = env.shadow_vp * vec4<f32>(wp + n * (env.shadow_params.z * (1.45 - max(dot(n, dl), 0.0))), 1.0);
    let suv = vec2<f32>(sc.x * 0.5 + 0.5, 0.5 - sc.y * 0.5);
    let d = sc.z / sc.w;
    let ts = env.shadow_params.y * 1.65;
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

fn tri_detail_grad(p: vec3<f32>) -> vec4<f32> {
    let a = sin(p.x * 1.13 + sin(p.y * 1.37 + p.z * 0.91));
    let b = sin(p.y * 1.29 + sin(p.z * 1.19 - p.x * 1.03));
    let c = sin(p.z * 1.21 + sin(p.x * 1.31 + p.y * 0.87));
    let cell = (a * b + b * c + c * a) * 0.3333;
    let gx = cos(p.x * 1.13 + sin(p.y * 1.37 + p.z * 0.91)) * (b + c);
    let gy = cos(p.y * 1.29 + sin(p.z * 1.19 - p.x * 1.03)) * (a + c);
    let gz = cos(p.z * 1.21 + sin(p.x * 1.31 + p.y * 0.87)) * (a + b);
    return vec4<f32>(gx, gy, gz, clamp(0.5 + cell * 0.65, 0.0, 1.0));
}

fn hash_cluster_color(cid: u32, inst_hash: u32) -> vec3<f32> {
    var h = (cid * 747796405u + inst_hash * 2891336453u + 1013904223u);
    h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
    h = (h >> 22u) ^ h;
    // Vivid perceptual HSV-like spread so adjacent Nanite clusters are unmistakably distinct!
    let hue = f32(h & 1023u) / 1023.0 * 6.0;
    let sat = 0.62 + 0.32 * (f32((h >> 10u) & 255u) / 255.0);
    let val = 0.42 + 0.46 * (f32((h >> 18u) & 255u) / 255.0);
    let k = vec3<f32>(
        clamp(abs(hue - 3.0) - 1.0, 0.0, 1.0),
        clamp(2.0 - abs(hue - 2.0), 0.0, 1.0),
        clamp(2.0 - abs(hue - 4.0), 0.0, 1.0),
    );
    let rgb = mix(vec3<f32>(1.0), k, sat) * val;
    return rgb * rgb; // linear space for AgX tonemap
}

@fragment
fn fs_main(in: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let v = normalize(-in.world_pos);
    var n = normalize(select(-in.world_n, in.world_n, front));

    // Debug Mode 1: Nanite Active Cluster Visualizer (distinct vivid random color per cluster!)
    if (draw.params.x > 0.5 && draw.params.x < 1.5) {
        let inst_h = u32(draw.params.z);
        let c_col = hash_cluster_color(in.cluster_info.x, inst_h);
        let dl = normalize(select(vec3<f32>(0.45, 0.78, 0.42), -env.dir_hemi[0].xyz, env.dir_hemi[0].w > 0.5));
        let ndl = 0.38 + 0.62 * max(dot(n, dl), 0.0);
        let rim = pow(1.0 - max(dot(n, v), 0.0), 3.0) * 0.14;
        return vec4<f32>(apply_fog(c_col * ndl + vec3<f32>(rim), in.world_pos), 1.0);
    }

    // Debug Mode 2: LOD Heatmap (LOD 0 emerald -> LOD 1 gold -> LOD 2 orange -> LOD 3 crimson)
    if (draw.params.x >= 1.5) {
        let lod = in.cluster_info.y;
        var l_col = vec3<f32>(0.08, 0.62, 0.24);
        if (lod == 1u) {
            l_col = vec3<f32>(0.76, 0.66, 0.08);
        } else if (lod == 2u) {
            l_col = vec3<f32>(0.85, 0.28, 0.05);
        } else if (lod >= 3u) {
            l_col = vec3<f32>(0.72, 0.06, 0.18);
        }
        let dl = normalize(select(vec3<f32>(0.45, 0.78, 0.42), -env.dir_hemi[0].xyz, env.dir_hemi[0].w > 0.5));
        let ndl = 0.36 + 0.64 * max(dot(n, dl), 0.0);
        return vec4<f32>(apply_fog(l_col * ndl, in.world_pos), 1.0);
    }

    // Normal Mode 0: Full Photorealistic Relightable Micropolygon PBR
    var albedo = in.albedo_op.rgb;
    var rough = in.pbr_params.x;
    let metal = in.pbr_params.y;
    var ao = in.pbr_params.z;
    let sss = in.pbr_params.w;
    let em = in.emissive;

    // Locked rest-space procedural cellular micro-normal + cavity AO (zero swimming on skinned meshes!)
    let is_terrain = draw.params.w < 0.25;
    if (is_terrain) {
        if (rough < 0.28) {
            // Shimmering oasis creek water ripples & crisp sky reflection micro-normals!
            let rip1 = tri_detail_grad(in.local_pos * 2.6 + vec3<f32>(0.4, 0.0, -0.7));
            let rip2 = tri_detail_grad(in.local_pos * 6.4 + vec3<f32>(-2.1, 0.0, 1.8));
            let wn_rip = (rip1.xyz * 0.65 + rip2.xyz * 0.35) * 0.055;
            n = normalize(vec3<f32>(n.x + wn_rip.x, max(n.y, 0.92), n.z + wn_rip.z));
            rough = clamp(rough * 0.72, 0.05, 0.24);
        } else {
            // Multi-octave wind-carved sandstone ripples, coarse desert gravel & stratified rock relief!
            let wind_rip = sin(in.local_pos.x * 1.85 + in.local_pos.z * 0.92 + sin(in.local_pos.z * 0.45) * 1.6);
            let dg_med = tri_detail_grad(in.local_pos * 1.15);
            let dg_fine = tri_detail_grad(in.local_pos * 4.8 + vec3<f32>(3.1, -1.7, 2.4));
            let dg_grit = tri_detail_grad(in.local_pos * 14.5 + vec3<f32>(-4.2, 2.3, -1.1));
            let rock_w = clamp(1.0 - n.y, 0.0, 1.0);
            let sand_n = vec3<f32>(wind_rip * 0.045, 0.0, wind_rip * 0.022) * (1.0 - rock_w);
            let micro_n = (dg_med.xyz * 0.42 + dg_fine.xyz * 0.36 + dg_grit.xyz * 0.22) * mix(0.11, 0.24, rock_w) + sand_n;
            n = normalize(n + micro_n);
            let grain = dg_med.w * 0.45 + dg_fine.w * 0.35 + dg_grit.w * 0.20;
            albedo = albedo * mix(0.84, 1.14, grain) * (1.0 + wind_rip * 0.03 * (1.0 - rock_w));
            ao = clamp(ao * mix(0.82, 1.06, grain), 0.16, 1.0);
            rough = clamp(rough + (0.5 - grain) * 0.16, 0.42, 0.98);
        }
    } else if (rough > 0.34) {
        let freq_mul = max(draw.params.w, 0.02);
        let dg1 = tri_detail_grad(in.local_pos * (28.0 * freq_mul));
        let dg2 = tri_detail_grad(in.local_pos * (68.0 * freq_mul) + vec3<f32>(5.1, -3.7, 2.4));
        let relief = clamp((rough - 0.32) * 0.28, 0.0, 0.19);
        let micro_n = (dg1.xyz * 0.65 + dg2.xyz * 0.35) * relief;
        n = normalize(n + micro_n);
        let cav = mix(0.84, 1.06, dg1.w * 0.65 + dg2.w * 0.35);
        ao = clamp(ao * cav, 0.14, 1.0);
        rough = clamp(rough + (0.5 - dg1.w) * 0.11, 0.18, 0.98);
        albedo = albedo * mix(0.90, 1.07, dg1.w);
    }

    let f0 = mix(vec3<f32>(0.04), albedo, metal);
    var lit = vec3<f32>(0.0);

    let dl = normalize(-env.dir_hemi[0].xyz);
    if (env.dir_hemi[0].w > 0.5) {
        let sh = mix(0.24, 1.0, shadow_vis(in.world_pos, n, dl));
        let sun_rad = env.dir_hemi[1].rgb * env.dir_hemi[1].w;
        lit = lit + eval_light(n, v, dl, sun_rad * sh, albedo, f0, rough, metal, sss);
        // Wet / enamel / water / gemstone clearcoat specular glint
        if (rough < 0.34) {
            let coat_w = smoothstep(0.34, 0.06, rough) * 0.60;
            let h = normalize(v + dl);
            let ndh = max(dot(n, h), 0.0);
            lit = lit + sun_rad * sh * (pow(ndh, 110.0) * 1.55 * coat_w);
        }
        // Warm sandstone floor bounce light on undersides
        let bounce_dir = normalize(vec3<f32>(-dl.x, -0.72, -dl.z));
        let bounce_ndl = max(dot(n, bounce_dir) * 0.5 + 0.5, 0.0);
        lit = lit + albedo * env.dir_hemi[3].rgb * bounce_ndl * (0.26 * ao * (1.0 - metal * 0.65));
        // Physically restrained grazing rim tinted by albedo
        let ndv = max(dot(n, v), 0.001);
        let rim_f = pow(1.0 - ndv, 3.6) * smoothstep(-0.20, 0.85, dot(n, dl) + 0.25);
        let spec_boost = mix(0.05, 0.28, (1.0 - rough) * (1.0 - rough));
        lit = lit + sun_rad * mix(albedo * 1.30, vec3<f32>(1.0, 0.90, 0.72), 0.24) * (rim_f * spec_boost * (0.30 + 0.70 * sh));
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

    let hemi = mix(env.dir_hemi[3].rgb * 1.24, env.dir_hemi[2].rgb * 1.12, n.y * 0.5 + 0.5);
    let amb = hemi * env.dir_hemi[2].w * albedo * ao * (1.0 - metal * 0.72);
    let ibl = eval_ibl_spec(n, v, f0, rough, ao);

    return vec4<f32>(apply_fog(lit + amb + ibl + em, in.world_pos), in.albedo_op.a);
}
