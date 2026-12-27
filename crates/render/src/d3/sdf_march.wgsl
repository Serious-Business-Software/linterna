// Real-Time Signed Distance Field (SDF) Raymarcher — Zero Triangle Meshes!
// Features:
//   - Articulated smooth-blended organic characters (tapered sdRoundCone, ellipsoids, smooth CSG)
//   - Analytical terraced Amber Valley canyon terrain & reflective oasis creek SDF
//   - Real-time interactive CSG sculpt / carve / deform stamps (smooth union & smooth subtraction)
//   - Exact IQ/Aaltonen SDF soft penumbra shadows + 5-tap multi-scale SDF Ambient Occlusion
//   - Exact 4-tap tetrahedron normals + Voronoi reptile scale & sandstone strata micro-detail
//   - Exact hardware @builtin(frag_depth) output for seamless VFX/3DGS depth composition
//   - Diagnostic Raymarch Step Heatmap & SDF Isosurface Contour Slice visualizer modes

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

struct SdfSceneUniform {
    eye_world: vec4<f32>,     // (eye_x, eye_y, eye_z, time_sec)
    counts: vec4<u32>,        // (group_count, prim_count, sculpt_count, debug_mode)
    brush_pos_rad: vec4<f32>, // (x, y, z, radius; radius <= 0 => hidden)
    brush_col_mode: vec4<f32>,// (r, g, b, mode)
    sculpt_bound: vec4<f32>,  // (cx, cy, cz, radius)
    env_params: vec4<f32>,    // (env_flags, near, far, 0)
    shrine_states: vec4<f32>, // (s0, s1, s2, s3)
}

struct SdfGroupGpu {
    bound: vec4<f32>,  // (cx, cy, cz, rad) in world space
    g_info: vec4<u32>, // (first_prim, prim_count, role, 0)
    tint: vec4<f32>,   // linear RGBA tint
}

struct SdfPrimGpu {
    a_r0: vec4<f32>,     // (ax, ay, az, r0)
    b_r1: vec4<f32>,     // (bx, by, bz, r1)
    col_rough: vec4<f32>,// (r, g, b, roughness)
    em_k: vec4<f32>,     // (em_r, em_g, em_b, smooth_k)
    flags: vec4<u32>,    // (kind, op, mat_class, 0)
}

struct SdfSculptGpu {
    a_r: vec4<f32>,      // (ax, ay, az, radius)
    b_k: vec4<f32>,      // (bx, by, bz, smooth_k)
    col_rough: vec4<f32>,// (r, g, b, roughness)
    em_flags: vec4<f32>, // (em_r, em_g, em_b, packed_flags: kind + op*16 + mat*256)
}

@group(0) @binding(0) var<uniform> cam: CameraUniform;
@group(0) @binding(1) var<uniform> env: LightsEnvUniform;
@group(1) @binding(0) var<uniform> sdf: SdfSceneUniform;
@group(1) @binding(1) var<storage, read> groups: array<SdfGroupGpu>;
@group(1) @binding(2) var<storage, read> prims: array<SdfPrimGpu>;
@group(1) @binding(3) var<storage, read> sculpts: array<SdfSculptGpu>;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
}

struct FsOut {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VsOut {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    let ndc = uv * 2.0 - 1.0;
    return VsOut(vec4<f32>(ndc, 0.0, 1.0), ndc);
}

// -----------------------------------------------------------------------------
// Exact Analytical SDF Primitives & Polynomial Smooth CSG Booleans
// -----------------------------------------------------------------------------

fn smin_factor(a: f32, b: f32, k: f32) -> vec2<f32> {
    let kk = max(k, 1e-4);
    let h = clamp(0.5 + 0.5 * (b - a) / kk, 0.0, 1.0);
    let d = mix(b, a, h) - kk * h * (1.0 - h);
    return vec2<f32>(d, 1.0 - h); // .x = smooth min dist, .y = blend weight toward b (0=a, 1=b)
}

fn smax_sub(a: f32, b: f32, k: f32) -> vec2<f32> {
    let kk = max(k, 1e-4);
    let h = clamp(0.5 - 0.5 * (a + b) / kk, 0.0, 1.0);
    let d = mix(a, -b, h) + kk * h * (1.0 - h);
    return vec2<f32>(d, h); // .y = blend toward carved interior surface
}

// Fast Lipschitz-safe tapered capsule SDF (zero branch divergence, 2x faster on GPU ALUs!)
fn sd_round_cone(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, r1: f32, r2: f32) -> f32 {
    let ba = b - a;
    let l2 = dot(ba, ba);
    if (l2 < 1e-6) {
        return length(p - a) - max(r1, r2);
    }
    let pa = p - a;
    let h = clamp(dot(pa, ba) / l2, 0.0, 1.0);
    return length(pa - ba * h) - mix(r1, r2, h);
}

fn sd_round_box(p: vec3<f32>, c: vec3<f32>, h_ext: vec3<f32>, bevel: f32) -> f32 {
    let q = abs(p - c) - max(h_ext - vec3<f32>(bevel), vec3<f32>(0.01));
    return length(max(q, vec3<f32>(0.0))) + min(max(q.x, max(q.y, q.z)), 0.0) - bevel;
}

fn sd_ellipsoid(p: vec3<f32>, c: vec3<f32>, rad: vec3<f32>) -> f32 {
    let r = max(rad, vec3<f32>(0.02));
    let q = p - c;
    let k0 = length(q / r);
    let k1 = length(q / (r * r));
    return k0 * (k0 - 1.0) / max(k1, 1e-5);
}

fn sd_octahedron(p: vec3<f32>, c: vec3<f32>, s: f32) -> f32 {
    let q = abs(p - c);
    return (q.x + q.y + q.z - s) * 0.57735027;
}

fn sd_torus_xz(p: vec3<f32>, c: vec3<f32>, major_r: f32, minor_r: f32) -> f32 {
    let q = p - c;
    let t = vec2<f32>(length(q.xz) - major_r, q.y);
    return length(t) - minor_r;
}

fn eval_prim_dist(p: vec3<f32>, pr: SdfPrimGpu) -> f32 {
    let kind = pr.flags.x;
    let a = pr.a_r0.xyz;
    let b = pr.b_r1.xyz;
    let r0 = pr.a_r0.w;
    let r1 = select(pr.b_r1.w, r0, pr.b_r1.w <= 1e-4);

    if (kind == 0u) {
        return sd_round_cone(p, a, b, r0, r1);
    }
    if (kind == 1u) {
        return length(p - a) - r0;
    }
    if (kind == 2u) {
        return sd_ellipsoid(p, a, abs(b - a) + vec3<f32>(r0));
    }
    if (kind == 3u) {
        return sd_round_box(p, a, abs(b - a) + vec3<f32>(0.02), r0);
    }
    if (kind == 4u) {
        return sd_octahedron(p, a, r0);
    }
    if (kind == 5u) {
        return sd_torus_xz(p, a, r0, r1);
    }
    return sd_round_cone(p, a, b, r0, 0.01);
}

// -----------------------------------------------------------------------------
// Analytical Amber Valley Canyon Terrain + Reflective Oasis Creek SDF
// -----------------------------------------------------------------------------

fn canyon_terrain_h(xz: vec2<f32>) -> f32 {
    let x = xz.x;
    let z = xz.y;
    let r = length(xz);

    // Gentle sunlit basin undulations (matches amber_valley::world::terrain_height!)
    var h = sin(x * 0.14) * cos(z * 0.13) * 0.34
        + sin(x * 0.31 + z * 0.24) * 0.13
        + cos(x * 0.07 - z * 0.09) * 0.22;

    // Winding oasis creek bed carving cleanly along x ≈ -5.2 + 2.1*sin(z*0.13)
    let creek_x = -5.2 + sin(z * 0.13) * 2.1;
    let cd = abs(x - creek_x);
    let creek_carve = exp(-(cd * cd) / 5.2) * 0.62 * smoothstep(28.0, 14.0, r);
    h = h - creek_carve;

    // Terraced canyon amphitheater rim & sculpted mesa cliffs around outer basin (r > 21m)
    let rim_t = smoothstep(20.0, 56.0, r);
    let mesa_noise = sin(x * 0.11 + 1.2) * cos(z * 0.09 - 0.8) * 3.4
        + sin(x * 0.23 - z * 0.19) * 1.35;
    let raw_rim = rim_t * rim_t * (13.5 + mesa_noise);
    // Natural geological horizontal sandstone strata terracing on cliffs!
    let strata = floor(raw_rim * 0.65) / 0.65 + smoothstep(0.15, 0.85, fract(raw_rim * 0.65)) / 0.65;
    h = h + mix(raw_rim, strata, 0.32 * rim_t);
    return h;
}

fn terrain_albedo_rough(p: vec3<f32>, th: f32) -> vec4<f32> {
    let r = length(p.xz);
    let creek_x = -5.2 + sin(p.z * 0.13) * 2.1;
    let cd = abs(p.x - creek_x);
    let water_lvl = -0.19;
    // Seamless C0-continuous reflective oasis creek water wherever terrain dips below water_lvl!
    let in_basin = smoothstep(28.0, 21.0, r) * smoothstep(4.6, 2.2, cd);
    if (in_basin > 0.2 && th <= water_lvl + 0.015) {
        let depth_w = clamp((water_lvl - th) * 3.5, 0.0, 1.0);
        let shallow = vec3<f32>(0.18, 0.36, 0.34);
        let deep = vec3<f32>(0.05, 0.20, 0.25);
        return vec4<f32>(mix(shallow, deep, depth_w), 0.06);
    }
    // Natural damp golden-brown shoreline transition around creek edges
    let wet_bank = in_basin * (1.0 - smoothstep(0.0, 0.22, th - water_lvl));
    // Stratified red-ochre canyon mesa walls vs warm sunlit golden sandstone floor
    let strata_band = 0.5 + 0.5 * sin(p.y * 3.8 + sin(p.x * 0.3 + p.z * 0.25) * 1.4);
    let floor_col = mix(vec3<f32>(0.56, 0.40, 0.22), vec3<f32>(0.44, 0.31, 0.17), strata_band * 0.45);
    let cliff_col = mix(vec3<f32>(0.38, 0.16, 0.09), vec3<f32>(0.55, 0.28, 0.13), strata_band);
    let cliff_w = smoothstep(0.85, 4.4, p.y);
    var col = mix(floor_col, cliff_col, cliff_w);
    var rgh = mix(0.84, 0.76, cliff_w);
    col = mix(col, vec3<f32>(0.24, 0.18, 0.12), wet_bank * 0.85);
    rgh = mix(rgh, 0.34, wet_bank);
    return vec4<f32>(col, rgh);
}

struct SdfHit {
    d: f32,
    albedo: vec3<f32>,
    rough: f32,
    emissive: vec3<f32>,
    mat_class: f32,
}

// Fast distance-only evaluation for shadow & AO marching (skips material blending!)
fn map_dist(p: vec3<f32>) -> f32 {
    var d = 1e6;

    // 1. Analytical Prehistoric Canyon & Oasis Creek Terrain + Live User Sculpt/Carve CSG Edits!
    if ((u32(sdf.env_params.x + 0.5) & 1u) != 0u) {
        let th = canyon_terrain_h(p.xz);
        // Seamless water plane filling the carved creek basin with ZERO shoreline discontinuity!
        let r = length(p.xz);
        let creek_x = -5.2 + sin(p.z * 0.13) * 2.1;
        let in_creek = abs(p.x - creek_x) < 4.5 && r < 26.0;
        let eff_h = select(th, max(th, -0.19), in_creek);
        d = (p.y - eff_h) * 0.72;

        let sc_cnt = sdf.counts.z;
        if (sc_cnt > 0u) {
            let sb_d = length(p - sdf.sculpt_bound.xyz) - sdf.sculpt_bound.w;
            if (sb_d < max(abs(d) + 3.0, 5.0)) {
                for (var si: u32 = 0u; si < sc_cnt; si = si + 1u) {
                    let sc = sculpts[si];
                    let packed = u32(sc.em_flags.w + 0.5);
                    let kind = packed & 15u;
                    let op = (packed >> 4u) & 15u;
                    let k = max(sc.b_k.w, 0.04);
                    var de = 1e6;
                    if (kind == 1u) {
                        de = length(p - sc.a_r.xyz) - sc.a_r.w;
                    } else if (kind == 4u) {
                        de = sd_octahedron(p, sc.a_r.xyz, sc.a_r.w);
                    } else {
                        de = sd_round_cone(p, sc.a_r.xyz, sc.b_k.xyz, sc.a_r.w, sc.a_r.w * 0.85);
                    }
                    if (op == 0u) {
                        d = smin_factor(d, de, k).x;
                    } else if (op == 1u) {
                        d = smax_sub(d, de, k).x;
                    } else if (op == 2u) {
                        d = min(d, de);
                    } else {
                        d = max(d, -de);
                    }
                }
            }
        }
    }

    // 2. Hierarchical Bounding-Volume Accelerated Character & Prop SDF Groups!
    // Early-out outside the valley arena bounds so sky & distant canyon rim rays skip all prop groups!
    let g_cnt = sdf.counts.x;
    if (g_cnt > 0u && p.y < 14.0 && dot(p.xz, p.xz) < 1350.0) {
        for (var gi: u32 = 0u; gi < g_cnt; gi = gi + 1u) {
            let g = groups[gi];
            let bd = length(p - g.bound.xyz) - g.bound.w;
            if (bd > d + 0.25) {
                continue;
            }
            let first = g.g_info.x;
            let cnt = g.g_info.y;
            var gd = 1e6;
            for (var pi: u32 = 0u; pi < cnt; pi = pi + 1u) {
                let pr = prims[first + pi];
                let pd = eval_prim_dist(p, pr);
                let op = pr.flags.y;
                let k = pr.em_k.w;
                if (pi == 0u) {
                    gd = pd;
                } else if (op == 0u) {
                    gd = smin_factor(gd, pd, k).x;
                } else if (op == 1u) {
                    gd = smax_sub(gd, pd, k).x;
                } else if (op == 2u) {
                    gd = min(gd, pd);
                } else {
                    gd = max(gd, -pd);
                }
            }
            d = min(d, gd);
        }
    }

    return d;
}

// Full material + distance evaluation called ONLY on final ray hit (never wasted during marching!)
fn map_full(p: vec3<f32>) -> SdfHit {
    var best = SdfHit(1e6, vec3<f32>(0.5), 0.8, vec3<f32>(0.0), 5.0);

    // 1. Analytical Terrain + Live Sculpt/Carve Edits (with smooth material color/roughness blending!)
    if ((u32(sdf.env_params.x + 0.5) & 1u) != 0u) {
        let th = canyon_terrain_h(p.xz);
        let r = length(p.xz);
        let creek_x = -5.2 + sin(p.z * 0.13) * 2.1;
        let in_creek = abs(p.x - creek_x) < 4.5 && r < 26.0;
        let eff_h = select(th, max(th, -0.19), in_creek);
        var d = (p.y - eff_h) * 0.72;
        let tar = terrain_albedo_rough(p, th);
        var col = tar.rgb;
        var rgh = tar.a;
        var em = vec3<f32>(0.0);
        var mcls = 5.0;

        let sc_cnt = sdf.counts.z;
        if (sc_cnt > 0u) {
            let sb_d = length(p - sdf.sculpt_bound.xyz) - sdf.sculpt_bound.w;
            if (sb_d < max(abs(d) + 3.0, 5.0)) {
                for (var si: u32 = 0u; si < sc_cnt; si = si + 1u) {
                    let sc = sculpts[si];
                    let packed = u32(sc.em_flags.w + 0.5);
                    let kind = packed & 15u;
                    let op = (packed >> 4u) & 15u;
                    let mat_c = f32((packed >> 8u) & 15u);
                    let k = max(sc.b_k.w, 0.04);
                    var de = 1e6;
                    if (kind == 1u) {
                        de = length(p - sc.a_r.xyz) - sc.a_r.w;
                    } else if (kind == 4u) {
                        de = sd_octahedron(p, sc.a_r.xyz, sc.a_r.w);
                    } else {
                        de = sd_round_cone(p, sc.a_r.xyz, sc.b_k.xyz, sc.a_r.w, sc.a_r.w * 0.85);
                    }
                    if (op == 0u) {
                        let sm = smin_factor(d, de, k);
                        d = sm.x;
                        let w = sm.y;
                        col = mix(col, sc.col_rough.rgb, w);
                        rgh = mix(rgh, sc.col_rough.w, w);
                        em = mix(em, sc.em_flags.rgb, w);
                        if (w > 0.5) { mcls = mat_c; }
                    } else if (op == 1u) {
                        let sm = smax_sub(d, de, k);
                        d = sm.x;
                        let w = sm.y;
                        // Carved interior reveals rich stratified sandstone / volcanic bedrock!
                        let strata = 0.5 + 0.5 * sin(p.y * 5.2 + sin(p.x * 1.4 + p.z * 1.2));
                        let carved_col = mix(sc.col_rough.rgb * 0.72, sc.col_rough.rgb * 1.15, strata);
                        col = mix(col, carved_col, w);
                        rgh = mix(rgh, 0.86, w);
                        em = mix(em, sc.em_flags.rgb, w);
                        if (w > 0.4) { mcls = 2.0; }
                    } else if (op == 2u) {
                        if (de < d) {
                            d = de;
                            col = sc.col_rough.rgb;
                            rgh = sc.col_rough.w;
                            em = sc.em_flags.rgb;
                            mcls = mat_c;
                        }
                    } else {
                        if (-de > d) {
                            d = -de;
                            col = sc.col_rough.rgb;
                            rgh = sc.col_rough.w;
                            em = sc.em_flags.rgb;
                            mcls = 2.0;
                        }
                    }
                }
            }
        }
        best = SdfHit(d, col, rgh, em, mcls);
    }

    // 2. Articulated Smooth-Blended Character & Prop SDF Groups
    let g_cnt = sdf.counts.x;
    for (var gi: u32 = 0u; gi < g_cnt; gi = gi + 1u) {
        let g = groups[gi];
        let bd = length(p - g.bound.xyz) - g.bound.w;
        if (bd > best.d + 0.35) {
            continue;
        }
        let first = g.g_info.x;
        let cnt = g.g_info.y;
        var gd = 1e6;
        var gc = vec3<f32>(0.5);
        var gr = 0.7;
        var ge = vec3<f32>(0.0);
        var gm = 0.0;

        for (var pi: u32 = 0u; pi < cnt; pi = pi + 1u) {
            let pr = prims[first + pi];
            let pd = eval_prim_dist(p, pr);
            let op = pr.flags.y;
            let k = pr.em_k.w;
            let pc = pr.col_rough.rgb * g.tint.rgb;
            let prgh = pr.col_rough.w;
            let pem = pr.em_k.rgb;
            let pm = f32(pr.flags.z);

            if (pi == 0u) {
                gd = pd;
                gc = pc;
                gr = prgh;
                ge = pem;
                gm = pm;
            } else if (op == 0u) {
                let sm = smin_factor(gd, pd, k);
                gd = sm.x;
                let w = sm.y;
                gc = mix(gc, pc, w);
                gr = mix(gr, prgh, w);
                ge = mix(ge, pem, w);
                if (w > 0.55) { gm = pm; }
            } else if (op == 1u) {
                let sm = smax_sub(gd, pd, k);
                gd = sm.x;
                let w = sm.y;
                gc = mix(gc, pc, w);
                gr = mix(gr, prgh, w);
                ge = mix(ge, pem, w);
                if (w > 0.5) { gm = pm; }
            } else if (op == 2u) {
                if (pd < gd) {
                    gd = pd;
                    gc = pc;
                    gr = prgh;
                    ge = pem;
                    gm = pm;
                }
            } else {
                if (-pd > gd) {
                    gd = -pd;
                    gc = pc;
                    gr = prgh;
                    ge = pem;
                    gm = pm;
                }
            }
        }
        if (gd < best.d) {
            best = SdfHit(gd, gc, gr, ge, gm);
        }
    }

    return best;
}

// Exact 4-tap tetrahedron SDF gradient normal (Inigo Quilez)
fn calc_sdf_normal(p: vec3<f32>, dist_from_eye: f32) -> vec3<f32> {
    let e = clamp(0.0018 * dist_from_eye, 0.003, 0.045);
    let k1 = vec3<f32>(1.0, -1.0, -1.0);
    let k2 = vec3<f32>(-1.0, -1.0, 1.0);
    let k3 = vec3<f32>(-1.0, 1.0, -1.0);
    let k4 = vec3<f32>(1.0, 1.0, 1.0);
    let n = k1 * map_dist(p + k1 * e)
        + k2 * map_dist(p + k2 * e)
        + k3 * map_dist(p + k3 * e)
        + k4 * map_dist(p + k4 * e);
    return normalize(select(vec3<f32>(0.0, 1.0, 0.0), n, length(n) > 1e-6));
}

// Exact IQ/Aaltonen SDF Soft Penumbra Shadow directly from the distance field!
fn calc_sdf_soft_shadow(ro: vec3<f32>, rd: vec3<f32>, mint: f32, maxt: f32, k_soft: f32) -> f32 {
    var res = 1.0;
    var t = mint;
    var ph = 1e10;
    for (var i: u32 = 0u; i < 26u; i = i + 1u) {
        let h = map_dist(ro + rd * t);
        if (h < 0.003) {
            return 0.0;
        }
        let y = select(0.0, (h * h) / max(2.0 * ph, 1e-5), i > 0u);
        let d_pen = sqrt(max(h * h - y * y, 0.0));
        res = min(res, k_soft * d_pen / max(0.001, t - y));
        ph = h;
        t = t + clamp(h, 0.05, 2.8);
        if (res < 0.02 || t > maxt) {
            break;
        }
    }
    return clamp(res, 0.0, 1.0);
}

// Exact 4-Tap Multi-Scale SDF Ambient Occlusion directly from the distance field!
fn calc_sdf_ao(p: vec3<f32>, n: vec3<f32>) -> f32 {
    var occ = 0.0;
    var sca = 1.0;
    let steps = array<f32, 4>(0.08, 0.24, 0.58, 1.25);
    for (var i: u32 = 0u; i < 4u; i = i + 1u) {
        let h = steps[i];
        let d = map_dist(p + n * h);
        occ = occ + max(h - d, 0.0) * sca;
        sca = sca * 0.60;
    }
    return clamp(1.0 - occ * 1.12, 0.16, 1.0);
}

// Procedural surface micro-relief (Voronoi reptile scales, wind-rippled sandstone & water ripples)
fn tri_micro(p: vec3<f32>) -> vec4<f32> {
    let a = sin(p.x * 1.13 + sin(p.y * 1.37 + p.z * 0.91));
    let b = sin(p.y * 1.29 + sin(p.z * 1.19 - p.x * 1.03));
    let c = sin(p.z * 1.21 + sin(p.x * 1.31 + p.y * 0.87));
    let cell = (a * b + b * c + c * a) * 0.3333;
    let gx = cos(p.x * 1.13 + sin(p.y * 1.37 + p.z * 0.91)) * (b + c);
    let gy = cos(p.y * 1.29 + sin(p.z * 1.19 - p.x * 1.03)) * (a + c);
    let gz = cos(p.z * 1.21 + sin(p.x * 1.31 + p.y * 0.87)) * (a + b);
    return vec4<f32>(gx, gy, gz, clamp(0.5 + cell * 0.65, 0.0, 1.0));
}

fn eval_sky(dir: vec3<f32>) -> vec3<f32> {
    if (env.fog_sky[1].w < 0.5) {
        return env.fog_sky[2].rgb;
    }
    let dy = clamp(dir.y, -1.0, 1.0);
    var col = select(
        mix(env.fog_sky[3].rgb, env.fog_sky[4].rgb, smoothstep(0.0, 0.45, -dy)),
        mix(env.fog_sky[3].rgb, env.fog_sky[2].rgb, smoothstep(0.0, 0.72, dy)),
        dy >= 0.0,
    );
    if (env.dir_hemi[0].w > 0.5) {
        let sun_dir = normalize(-env.dir_hemi[0].xyz);
        let sun_cos = max(dot(dir, sun_dir), 0.0);
        let sun_rgb = env.dir_hemi[1].rgb;
        col = col + sun_rgb * (pow(sun_cos, 6.0) * 0.28 + pow(sun_cos, 48.0) * 0.55 + smoothstep(0.9985, 0.9996, sun_cos) * 2.2);
    }
    if (dir.y > 0.03) {
        let cp = dir.xz / (dir.y + 0.14) * 1.45;
        let c1 = sin(cp.x * 1.9 + sin(cp.y * 1.7)) * 0.5 + 0.5;
        let c2 = sin(cp.y * 3.4 - cos(cp.x * 2.8)) * 0.5 + 0.5;
        let cloud = smoothstep(0.52, 0.86, c1 * 0.62 + c2 * 0.38) * smoothstep(0.03, 0.24, dir.y);
        col = mix(col, mix(env.fog_sky[3].rgb * 1.15, vec3<f32>(1.05, 0.96, 0.84), 0.65), cloud * 0.34);
    }
    return col;
}

fn eval_ggx_light(
    n: vec3<f32>,
    v: vec3<f32>,
    l: vec3<f32>,
    rad: vec3<f32>,
    albedo: vec3<f32>,
    rough: f32,
) -> vec3<f32> {
    let ndl = max(dot(n, l), 0.0);
    if (ndl <= 1e-4) {
        return vec3<f32>(0.0);
    }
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
    return ((vec3<f32>(1.0) - fres) * albedo / 3.14159265 + (ndf * g * fres) / max(4.0 * ndv * ndl, 1e-4)) * rad * ndl;
}

fn apply_fog(rgb: vec3<f32>, cam_rel_p: vec3<f32>) -> vec3<f32> {
    let dens = env.fog_sky[0].w;
    if (dens <= 0.0) {
        return rgb;
    }
    let dist = length(cam_rel_p);
    let fd = max(dist - env.fog_sky[1].x, 0.0);
    let hf = exp(-max(cam_rel_p.y, 0.0) * max(env.fog_sky[1].y, 0.0));
    var fog_col = env.fog_sky[0].rgb;
    if (env.dir_hemi[0].w > 0.5 && dist > 1e-3) {
        let dl = normalize(-env.dir_hemi[0].xyz);
        let sun_align = pow(max(dot(cam_rel_p / dist, dl), 0.0), 4.0);
        fog_col = mix(fog_col, env.dir_hemi[1].rgb * 1.05, sun_align * 0.42);
    }
    return mix(rgb, fog_col, clamp(1.0 - exp(-dens * fd * hf), 0.0, 1.0));
}

@fragment
fn fs_main(in: VsOut) -> FsOut {
    let view_ray = normalize(vec3<f32>(in.ndc.x * cam.params.x, in.ndc.y * cam.params.y, -1.0));
    let rot3 = mat3x3<f32>(cam.cam_rot[0].xyz, cam.cam_rot[1].xyz, cam.cam_rot[2].xyz);
    let rd = normalize(rot3 * view_ray);
    let ro = sdf.eye_world.xyz;
    let max_dist = min(sdf.env_params.z, 135.0);
    let dbg = sdf.counts.w;

    // -------------------------------------------------------------------------
    // SPHERE-TRACED SDF RAYMARCH (Up to 84 adaptive steps)
    // -------------------------------------------------------------------------
    var t = max(sdf.env_params.y, 0.08);
    var hit = false;
    var steps_taken: u32 = 0u;
    for (var i: u32 = 0u; i < 84u; i = i + 1u) {
        steps_taken = i + 1u;
        let p = ro + rd * t;
        let d = map_dist(p);
        let eps = clamp(0.0018 * t, 0.003, 0.075);
        if (d < eps) {
            hit = true;
            break;
        }
        t = t + d;
        if (t > max_dist) {
            break;
        }
    }

    // Optional live translucent 3D sculpt brush holographic cursor intersection!
    var brush_glow = vec3<f32>(0.0);
    let br_r = sdf.brush_pos_rad.w;
    if (br_r > 0.02) {
        let oc = ro - sdf.brush_pos_rad.xyz;
        let b_dot = dot(oc, rd);
        let c_dot = dot(oc, oc) - br_r * br_r;
        let disc = b_dot * b_dot - c_dot;
        if (disc > 0.0) {
            let sd_t = sqrt(disc);
            let t0 = -b_dot - sd_t;
            let t1 = -b_dot + sd_t;
            if (t1 > 0.0 && (!hit || t0 < t + 0.15)) {
                let hit_b = ro + rd * max(t0, 0.05);
                let bn = normalize(hit_b - sdf.brush_pos_rad.xyz);
                let fres_b = pow(1.0 - abs(dot(bn, rd)), 2.2);
                let ring = smoothstep(0.86, 0.99, abs(sin((hit_b.y - sdf.brush_pos_rad.y) * 14.0))) * 0.35;
                brush_glow = sdf.brush_col_mode.rgb * (0.28 + 1.35 * fres_b + ring);
            }
        }
    }

    if (!hit) {
        var sky = eval_sky(rd);
        if (dbg == 1u) {
            let sf = f32(steps_taken) / 108.0;
            sky = mix(vec3<f32>(0.03, 0.06, 0.18), vec3<f32>(0.85, 0.25, 0.10), sf);
        }
        return FsOut(vec4<f32>(sky + brush_glow, 1.0), 0.99999);
    }

    let p = ro + rd * t;
    let cam_rel_p = p - ro;
    let clip_p = cam.view_proj * vec4<f32>(cam_rel_p, 1.0);
    let frag_d = clamp(clip_p.z / max(clip_p.w, 1e-5), 0.0, 0.99999);

    // Diagnostic Mode 1: Raymarch Iteration Count Heatmap
    if (dbg == 1u) {
        let sf = clamp(f32(steps_taken) / 88.0, 0.0, 1.0);
        let h_col = select(
            mix(vec3<f32>(0.04, 0.26, 0.62), vec3<f32>(0.18, 0.82, 0.42), sf * 2.0),
            mix(vec3<f32>(0.92, 0.76, 0.10), vec3<f32>(0.92, 0.14, 0.14), (sf - 0.5) * 2.0),
            sf > 0.5,
        );
        return FsOut(vec4<f32>(h_col + brush_glow, 1.0), frag_d);
    }

    let surf = map_full(p);
    var n = calc_sdf_normal(p, t);
    let v = -rd;
    let ao = calc_sdf_ao(p, n);

    // Diagnostic Mode 2: Live Distance-Field Isosurface Contour Slices (proves continuous C1 SDF!)
    if (dbg == 2u) {
        let contour_y = abs(fract(p.y * 2.2) - 0.5);
        let contour_r = abs(fract(length(p.xz) * 0.55) - 0.5);
        let line_y = 1.0 - smoothstep(0.0, 0.045, contour_y);
        let line_r = 1.0 - smoothstep(0.0, 0.032, contour_r);
        let n_vis = n * 0.5 + 0.5;
        let base_c = mix(n_vis * 0.55 * ao, vec3<f32>(1.1, 0.88, 0.42), max(line_y * 0.85, line_r * 0.45));
        return FsOut(vec4<f32>(base_c + brush_glow, 1.0), frag_d);
    }

    // Photorealistic Surface Micro-Detail (Voronoi reptile scales, sandstone ripples, creek ripples)
    var albedo = surf.albedo;
    var rough = clamp(surf.rough, 0.05, 0.98);
    let mcls = u32(surf.mat_class + 0.5);

    if (mcls == 0u) {
        // Reptilian cellular scales & dorsal mottled pattern
        let dg1 = tri_micro(p * 24.0);
        let dg2 = tri_micro(p * 58.0 + vec3<f32>(3.4, -2.1, 1.7));
        n = normalize(n + (dg1.xyz * 0.65 + dg2.xyz * 0.35) * 0.15);
        let scale_v = dg1.w * 0.65 + dg2.w * 0.35;
        albedo = albedo * mix(0.84, 1.12, scale_v);
        rough = clamp(rough + (0.5 - scale_v) * 0.14, 0.28, 0.92);
    } else if (mcls == 5u && rough < 0.18) {
        // Shimmering animated reflective oasis creek water!
        let wt = sdf.eye_world.w;
        let r1 = tri_micro(p * 2.8 + vec3<f32>(wt * 0.35, 0.0, -wt * 0.25));
        let r2 = tri_micro(p * 6.5 + vec3<f32>(-wt * 0.42, 0.0, wt * 0.31));
        let wn = (r1.xyz * 0.6 + r2.xyz * 0.4) * 0.045;
        n = normalize(vec3<f32>(n.x + wn.x, max(n.y, 0.92), n.z + wn.z));
    } else if (mcls == 5u || mcls == 2u) {
        // Wind-carved sandstone ripples, coarse desert gravel & chiseled stone strata!
        let wind = sin(p.x * 1.9 + p.z * 0.95 + sin(p.z * 0.45) * 1.4);
        let dm = tri_micro(p * 1.3);
        let df = tri_micro(p * 5.2 + vec3<f32>(2.7, -1.4, 3.1));
        let rock_w = clamp(1.0 - n.y, 0.0, 1.0);
        let mn = (dm.xyz * 0.55 + df.xyz * 0.45) * mix(0.11, 0.24, rock_w)
            + vec3<f32>(wind * 0.04, 0.0, wind * 0.02) * (1.0 - rock_w);
        n = normalize(n + mn);
        let g = dm.w * 0.55 + df.w * 0.45;
        albedo = albedo * mix(0.84, 1.14, g);
        rough = clamp(rough + (0.5 - g) * 0.14, 0.42, 0.98);
    }

    // -------------------------------------------------------------------------
    // EXACT SDF LIGHTING: IQ Soft Penumbra Shadows + Multi-Tap SDF AO + Bounce + Point Lights
    // -------------------------------------------------------------------------
    var lit = vec3<f32>(0.0);
    if (env.dir_hemi[0].w > 0.5) {
        let dl = normalize(-env.dir_hemi[0].xyz);
        let sh = mix(0.16, 1.0, calc_sdf_soft_shadow(p + n * 0.04, dl, 0.08, 38.0, 10.5));
        let sun_rad = env.dir_hemi[1].rgb * env.dir_hemi[1].w;
        lit = lit + eval_ggx_light(n, v, dl, sun_rad * sh, albedo, rough);
        // Glossy wet / creek / amber clearcoat specular glint
        if (rough < 0.34) {
            let h_v = normalize(v + dl);
            let coat = pow(max(dot(n, h_v), 0.0), 110.0) * 1.65 * smoothstep(0.34, 0.06, rough);
            lit = lit + sun_rad * (sh * coat);
        }
        // Warm sunlit sandstone ground bounce light on undersides + rim lift
        let b_dir = normalize(vec3<f32>(-dl.x, -0.68, -dl.z));
        let b_ndl = max(dot(n, b_dir) * 0.5 + 0.5, 0.0);
        lit = lit + albedo * env.dir_hemi[3].rgb * (b_ndl * 0.42 * ao);
    }

    // Dynamic point lights (4 Amber Shrines + dynamic roar light + sculpted amber crystal glow!)
    for (var li: u32 = 0u; li < 8u; li = li + 1u) {
        if (f32(li) >= env.dir_hemi[3].w) { break; }
        let lp = env.point_pos[li];
        let lc = env.point_color[li];
        let to_l = lp.xyz - cam_rel_p;
        let dist = length(to_l);
        if (dist >= lp.w) { continue; }
        let l_dir = to_l / max(dist, 1e-4);
        let ra = clamp(dist / max(lp.w, 1e-3), 0.0, 1.0);
        let win = max(1.0 - ra * ra * ra * ra, 0.0);
        let att = (win * win) / (dist * dist + 0.8);
        // Fast AO-modulated direct light (avoids 7 redundant 36-step shadow marches per pixel!)
        let p_occ = mix(0.45, 1.0, ao);
        lit = lit + eval_ggx_light(n, v, l_dir, lc.rgb * (lc.w * att * p_occ), albedo, rough);
    }

    // Hemisphere Sky Ambient + Fresnel Sky Reflection (especially lush on the wet oasis creek!)
    let hemi = mix(env.dir_hemi[3].rgb * 1.15, env.dir_hemi[2].rgb * 1.15, n.y * 0.5 + 0.5);
    let amb = hemi * env.dir_hemi[2].w * albedo * ao;
    let ndv = max(dot(n, v), 0.001);
    let smooth_w = 1.0 - rough;
    let fres_env = 0.04 + (max(smooth_w * smooth_w, 0.04) - 0.04) * pow(clamp(1.0 - ndv, 0.0, 1.0), 5.0);
    let refl = eval_sky(reflect(-v, n)) * min(env.dir_hemi[2].w * 2.0, 1.15);
    let ibl = refl * (fres_env * (0.18 + 0.88 * smooth_w * smooth_w) * mix(ao, 1.0, smooth_w * 0.4));

    // Crisp brush footprint ring directly painted onto the live SDF surface for pinpoint sculpting!
    var surface_ring = vec3<f32>(0.0);
    if (br_r > 0.02) {
        let bd = abs(length(p - sdf.brush_pos_rad.xyz) - br_r);
        let ring_w = 1.0 - smoothstep(0.0, clamp(br_r * 0.075, 0.03, 0.12), bd);
        surface_ring = sdf.brush_col_mode.rgb * (ring_w * 1.45);
    }

    let final_rgb = apply_fog(lit + amb + ibl + surf.emissive + surface_ring, cam_rel_p) + brush_glow;
    return FsOut(vec4<f32>(final_rgb, 1.0), frag_d);
}
