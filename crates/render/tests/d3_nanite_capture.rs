#![cfg(feature = "d3")]

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, ClusterCutQuery, ClusterMeshId, ClusterPack, ClusterRenderMode, DebugLine3d,
    DrawItem3d, DrawList3d, DrawSlice3d, Environment3d, LNAN_FLAG_DOUBLE_SIDED, LNAN_HEADER_BYTES,
    LNAN_MAGIC, LNAN_VERSION, Light3dKind, ManyLightMode3d, Material3d, NeuralRefine3d, Pose3d,
    Primitive3d, Projection3d, SdfBoolOp, SdfBrushPreview3d, SdfDebugMode3d, SdfGroup3d,
    SdfMatClass, SdfPrim3d, SdfPrimKind, SdfScene3d, SdfSculptEdit3d, Sky3d, evaluate_cluster_cut,
    extract_frustum_planes, parse_lnan_hierarchy,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::lines::LINES_WGSL;
use render::d3::nanite::{NANITE_SHADOW_WGSL, NANITE_WGSL, NaniteVertex3d};
use render::d3::neural::{NANITE_GBUF_WGSL, NEURAL_REFINE_WGSL, NEURAL_SKY_WGSL};
use render::d3::restir::{RESTIR_NAIVE_WGSL, RESTIR_SPATIAL_WGSL, RESTIR_TEMPORAL_WGSL};
use render::d3::sdf::SDF_MARCH_WGSL;
use std::sync::{Arc, OnceLock};

/// Builds a synthetic 2-LOD `.lnan` v1 cluster DAG (4 LOD0 quad clusters + 1 LOD1 parent quad cluster)
/// centered at (0, 1.5, 0) for unit-testing `.lnan` parsing, Karis DAG cuts, streaming, and GPU rendering.
fn build_test_cluster_pack() -> &'static ClusterPack {
    static PACK: OnceLock<ClusterPack> = OnceLock::new();
    PACK.get_or_init(|| {
        let mut verts: Vec<NaniteVertex3d> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();

        struct ClSpec {
            center: [f32; 3],
            radius: f32,
            p_center: [f32; 3],
            p_radius: f32,
            lod_err: f32,
            p_err: f32,
            lod: u32,
            v_off: u32,
            v_cnt: u32,
            i_off: u32,
            t_cnt: u32,
        }

        let mut clusters: Vec<ClSpec> = Vec::new();
        let make_vert = |p: [f32; 3], cid: u32, lod: u32| NaniteVertex3d {
            pos: p,
            normal: [0.0, 0.0, 1.0],
            rgba_u32: u32::from_le_bytes([220, 128, 52, 255]),
            pbr_u32: u32::from_le_bytes([118, 12, 240, 20]),
            em_u32: 0,
            skin_u32: u32::from_le_bytes([0, 0, 255, 0]),
            cluster_meta: (cid & 0xFFFF) | ((lod & 0xFF) << 16),
            micro_seed: cid.wrapping_mul(2654435761),
        };

        // 4 LOD0 quadrant clusters spanning x in [-1, 1], y in [0.5, 2.5], z = 0
        let quads = [
            (-1.0f32, 0.0f32, 0.5f32, 1.5f32),
            (0.0, 1.0, 0.5, 1.5),
            (-1.0, 0.0, 1.5, 2.5),
            (0.0, 1.0, 1.5, 2.5),
        ];
        for (ci, &(x0, x1, y0, y1)) in quads.iter().enumerate() {
            let v_off = verts.len() as u32;
            let i_off = indices.len() as u32;
            let cid = ci as u32;
            verts.push(make_vert([x0, y0, 0.0], cid, 0));
            verts.push(make_vert([x1, y0, 0.0], cid, 0));
            verts.push(make_vert([x1, y1, 0.0], cid, 0));
            verts.push(make_vert([x0, y1, 0.0], cid, 0));
            indices.extend_from_slice(&[v_off, v_off + 1, v_off + 2, v_off, v_off + 2, v_off + 3]);
            clusters.push(ClSpec {
                center: [(x0 + x1) * 0.5, (y0 + y1) * 0.5, 0.0],
                radius: 0.72,
                p_center: [0.0, 1.5, 0.0],
                p_radius: 1.45,
                lod_err: 0.0,
                p_err: 0.04,
                lod: 0,
                v_off,
                v_cnt: 4,
                i_off,
                t_cnt: 2,
            });
        }
        // 1 LOD1 root cluster covering the entire [-1, 1] x [0.5, 2.5] quad
        {
            let v_off = verts.len() as u32;
            let i_off = indices.len() as u32;
            let cid = 4u32;
            verts.push(make_vert([-1.0, 0.5, 0.0], cid, 1));
            verts.push(make_vert([1.0, 0.5, 0.0], cid, 1));
            verts.push(make_vert([1.0, 2.5, 0.0], cid, 1));
            verts.push(make_vert([-1.0, 2.5, 0.0], cid, 1));
            indices.extend_from_slice(&[v_off, v_off + 1, v_off + 2, v_off, v_off + 2, v_off + 3]);
            clusters.push(ClSpec {
                center: [0.0, 1.5, 0.0],
                radius: 1.45,
                p_center: [0.0, 1.5, 0.0],
                p_radius: 1.45,
                lod_err: 0.04,
                p_err: f32::INFINITY,
                lod: 1,
                v_off,
                v_cnt: 4,
                i_off,
                t_cnt: 2,
            });
        }

        let mut buf: Vec<u8> = Vec::new();
        buf.extend_from_slice(LNAN_MAGIC);
        buf.extend_from_slice(&LNAN_VERSION.to_le_bytes());
        buf.extend_from_slice(&(clusters.len() as u32).to_le_bytes());
        buf.extend_from_slice(&1u32.to_le_bytes()); // 1 streaming page
        buf.extend_from_slice(&1u32.to_le_bytes()); // 1 bone
        buf.extend_from_slice(&2u32.to_le_bytes()); // 2 LODs
        buf.extend_from_slice(&2.6f32.to_le_bytes());
        buf.extend_from_slice(&LNAN_FLAG_DOUBLE_SIDED.to_le_bytes());
        assert_eq!(buf.len(), LNAN_HEADER_BYTES);

        for c in &clusters {
            for f in c.center {
                buf.extend_from_slice(&f.to_le_bytes());
            }
            buf.extend_from_slice(&c.radius.to_le_bytes());
            for f in c.p_center {
                buf.extend_from_slice(&f.to_le_bytes());
            }
            buf.extend_from_slice(&c.p_radius.to_le_bytes());
            buf.extend_from_slice(&c.lod_err.to_le_bytes());
            buf.extend_from_slice(&c.p_err.to_le_bytes());
            buf.extend_from_slice(&0u32.to_le_bytes()); // page_index
            buf.extend_from_slice(&c.lod.to_le_bytes());
            buf.extend_from_slice(&c.v_off.to_le_bytes());
            buf.extend_from_slice(&c.v_cnt.to_le_bytes());
            buf.extend_from_slice(&c.i_off.to_le_bytes());
            buf.extend_from_slice(&c.t_cnt.to_le_bytes());
        }

        let payload_offset = (buf.len() + 16) as u32;
        buf.extend_from_slice(&payload_offset.to_le_bytes());
        buf.extend_from_slice(&(verts.len() as u32).to_le_bytes());
        buf.extend_from_slice(&(indices.len() as u32).to_le_bytes());
        buf.extend_from_slice(&(clusters.len() as u32).to_le_bytes());

        buf.extend_from_slice(bytemuck::cast_slice(&verts));
        buf.extend_from_slice(bytemuck::cast_slice(&indices));

        let bytes: &'static [u8] = Box::leak(buf.into_boxed_slice());
        let blobs: &'static [&'static [u8]] = Box::leak(vec![bytes].into_boxed_slice());
        ClusterPack { blobs }
    })
}

fn render_cluster_scene(
    cap: &mut Capturer,
    mode: ClusterRenderMode,
    bone_shift_x: i32,
) -> render::readback::RgbaImage {
    let pack = build_test_cluster_pack();
    let mut list = DrawList3d::default();
    let proj = Projection3d::Perspective {
        fov_y: Angle::from_degrees(48),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(80),
    };
    list.set_camera(Camera3d::look_at(
        WorldPos3::from_units(Fx::ZERO, Fx::from_int(2), Fx::from_int(5)),
        WorldPos3::from_units(Fx::ZERO, Fx::ratio(15, 10), Fx::ZERO),
        Vec3Fx::Y,
        proj,
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Gradient {
            zenith: Color::Rgba(Rgba::rgb(60, 100, 160)),
            horizon: Color::Rgba(Rgba::rgb(230, 195, 150)),
            nadir: Color::Rgba(Rgba::rgb(90, 80, 75)),
        },
        ambient_intensity: Fx::ratio(1, 4),
        ..Environment3d::default()
    });
    list.push(
        1,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::ratio(-1, 2), Fx::from_int(-1), Fx::ratio(-1, 2)),
            },
            color: Color::Rgba(Rgba::rgb(255, 235, 200)),
            intensity: Fx::from_int(3),
            shadows: true,
        },
    );
    list.push(
        2,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: WorldPos3::default(),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::new(Fx::from_int(14), Fx::ONE, Fx::from_int(14)),
            shape: Primitive3d::Plane,
            material: Material3d::pbr(Color::Rgba(Rgba::rgb(200, 195, 185))),
            cast_shadows: false,
        },
    );
    let skin_pose = if bone_shift_x != 0 {
        let mut mat = Affine3::IDENTITY;
        mat.translation = Vec3Fx::new(Fx::from_int(bone_shift_x), Fx::ZERO, Fx::ZERO);
        list.alloc_skin_pose(&[mat])
    } else {
        DrawSlice3d::default()
    };
    list.push(
        3,
        DrawItem3d::ClusterMesh {
            pose: Pose3d {
                pos: WorldPos3::default(),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::ONE,
            mesh: ClusterMeshId { pack, index: 0 },
            skin_pose,
            tint: Color::White,
            pixel_error_target: Fx::ONE,
            mode,
            cast_shadows: true,
        },
    );
    cap.capture_3d(&list, &DrawList::default(), [256, 256])
        .unwrap()
}

#[test]
fn lnan_roundtrip_karis_cut_and_wgsl_validation() {
    let pack = build_test_cluster_pack();
    let hier = parse_lnan_hierarchy(pack.blobs[0]).expect("valid .lnan hierarchy");
    assert_eq!(hier.header.cluster_count, 5);
    assert_eq!(hier.header.lod_count, 2);
    assert_eq!(hier.pages.len(), 1);

    // Build standard perspective projection looking down -Z
    let f = 1.0f32 / (24.0f32.to_radians()).tan();
    let n = 0.1f32;
    let far = 120.0f32;
    let d = n - far;
    let vp = [
        [f, 0.0, 0.0, 0.0],
        [0.0, f, 0.0, 0.0],
        [0.0, 0.0, (n - d) / d, -1.0],
        [0.0, 0.0, n * (n - d) / d, 0.0],
    ];
    let frustum = extract_frustum_planes(&vp);
    let mut active = Vec::new();

    // Near camera (-5m): parent error projects > 1px -> selects all 4 LOD0 clusters!
    let near_stats = evaluate_cluster_cut(
        &hier,
        &ClusterCutQuery {
            cam_rel_pos: [0.0, -1.5, -5.0],
            rot: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
            frustum: &frustum,
            proj_pixels_per_rad: 360.0 * f,
            pixel_error_target: 1.0,
            skinned: false,
        },
        &mut active,
    );
    assert_eq!(near_stats.active_clusters, 4);
    assert_eq!(near_stats.lod_clusters[0], 4);
    assert_eq!(near_stats.lod_clusters[1], 0);

    // Far camera (-80m): parent error projects <= 1px -> swaps cleanly to single LOD1 root cluster!
    let far_stats = evaluate_cluster_cut(
        &hier,
        &ClusterCutQuery {
            cam_rel_pos: [0.0, -1.5, -80.0],
            rot: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
            frustum: &frustum,
            proj_pixels_per_rad: 360.0 * f,
            pixel_error_target: 1.0,
            skinned: false,
        },
        &mut active,
    );
    assert_eq!(far_stats.active_clusters, 1);
    assert_eq!(far_stats.lod_clusters[0], 0);
    assert_eq!(far_stats.lod_clusters[1], 1);

    // Behind camera (+12m): all clusters frustum-culled!
    let culled_stats = evaluate_cluster_cut(
        &hier,
        &ClusterCutQuery {
            cam_rel_pos: [0.0, -1.5, 12.0],
            rot: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
            frustum: &frustum,
            proj_pixels_per_rad: 360.0 * f,
            pixel_error_target: 1.0,
            skinned: false,
        },
        &mut active,
    );
    assert_eq!(culled_stats.active_clusters, 0);
    assert_eq!(culled_stats.frustum_culled_clusters, 5);

    // Validate all Nanite + Neural G-buffer + Ray Reconstruction + ReSTIR DI WGSL shaders with Naga
    for (name, src) in [
        ("nanite.wgsl", NANITE_WGSL),
        ("nanite_shadow.wgsl", NANITE_SHADOW_WGSL),
        ("nanite_gbuf.wgsl", NANITE_GBUF_WGSL),
        ("neural_sky.wgsl", NEURAL_SKY_WGSL),
        ("neural_refine.wgsl", NEURAL_REFINE_WGSL),
        ("restir_naive.wgsl", RESTIR_NAIVE_WGSL),
        ("restir_temporal.wgsl", RESTIR_TEMPORAL_WGSL),
        ("restir_spatial.wgsl", RESTIR_SPATIAL_WGSL),
        ("sdf_march.wgsl", SDF_MARCH_WGSL),
        ("lines.wgsl", LINES_WGSL),
    ] {
        let module = naga::front::wgsl::parse_str(src)
            .unwrap_or_else(|e| panic!("{name} parse failed: {}", e.emit_to_string(src)));
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        );
        validator
            .validate(&module)
            .unwrap_or_else(|e| panic!("{name} validation failed: {e}"));
    }
}

#[test]
fn cluster_mesh_renders_pbr_cluster_colors_and_skinning() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    let pbr = render_cluster_scene(&mut cap, ClusterRenderMode::Pbr, 0);
    let viz = render_cluster_scene(&mut cap, ClusterRenderMode::ClusterColors, 0);
    let shifted = render_cluster_scene(&mut cap, ClusterRenderMode::Pbr, 2);

    // 1. PBR mode renders warm copper-amber center pixels
    let px = pbr.pixel(128, 128);
    assert!(
        px[0] > px[2] + 30,
        "expected warm PBR cluster color near center, got {:?}",
        px
    );

    // 2. ClusterColors mode paints distinct quadrants different random colors!
    let q_tl = viz.pixel(104, 104);
    let q_tr = viz.pixel(152, 104);
    let q_bl = viz.pixel(104, 152);
    let q_br = viz.pixel(152, 152);
    let distinct_pairs = [(q_tl, q_tr), (q_tl, q_bl), (q_tr, q_br), (q_bl, q_br)]
        .into_iter()
        .filter(|(a, b)| {
            a[0].abs_diff(b[0]) as u32 + a[1].abs_diff(b[1]) as u32 + a[2].abs_diff(b[2]) as u32
                > 30
        })
        .count();
    assert!(
        distinct_pairs >= 3,
        "expected distinct random cluster colors across quadrants, got TL={q_tl:?} TR={q_tr:?} BL={q_bl:?} BR={q_br:?}"
    );

    // 3. GPU LBS bone translation visibly moves the virtualized cluster mesh
    let mut moved = 0u64;
    for y in 40..210 {
        for x in 40..210 {
            let a = pbr.pixel(x, y);
            let b = shifted.pixel(x, y);
            if a[0].abs_diff(b[0]) as u32 + a[1].abs_diff(b[1]) as u32 + a[2].abs_diff(b[2]) as u32
                > 35
            {
                moved += 1;
            }
        }
    }
    assert!(
        moved > 400,
        "expected GPU skinning to shift cluster mesh visibly (moved pixels: {moved})"
    );
}

#[test]
fn neural_gbuffer_and_split_screen_ray_reconstruction_render_cleanly() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    let pack = build_test_cluster_pack();
    let render_neural = |cap: &mut Capturer, split_x: Fx, debug_view: u8| {
        let mut list = DrawList3d::default();
        let proj = Projection3d::Perspective {
            fov_y: Angle::from_degrees(48),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(80),
        };
        list.set_camera(Camera3d::look_at(
            WorldPos3::from_units(Fx::ZERO, Fx::from_int(2), Fx::from_int(5)),
            WorldPos3::from_units(Fx::ZERO, Fx::ratio(15, 10), Fx::ZERO),
            Vec3Fx::Y,
            proj,
        ));
        list.set_environment(Environment3d {
            sky: Sky3d::Gradient {
                zenith: Color::Rgba(Rgba::rgb(40, 84, 156)),
                horizon: Color::Rgba(Rgba::rgb(244, 210, 168)),
                nadir: Color::Rgba(Rgba::rgb(138, 120, 96)),
            },
            ambient_intensity: Fx::ratio(35, 100),
            ..Environment3d::default()
        });
        list.set_neural_refine(NeuralRefine3d {
            enabled: true,
            split_x,
            bounce_strength: Fx::ratio(120, 100),
            detail_strength: Fx::ratio(115, 100),
            temporal_weight: Fx::ratio(80, 100),
            debug_view,
            lighting_mode: ManyLightMode3d::Off,
        });
        list.push(
            1,
            DrawItem3d::Light {
                kind: Light3dKind::Directional {
                    direction: Vec3Fx::new(Fx::ratio(-1, 2), Fx::from_int(-1), Fx::ratio(-1, 2)),
                },
                color: Color::Rgba(Rgba::rgb(255, 232, 192)),
                intensity: Fx::from_int(4),
                shadows: true,
            },
        );
        list.push(
            2,
            DrawItem3d::ClusterMesh {
                pose: Pose3d {
                    pos: WorldPos3::default(),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::ONE,
                mesh: ClusterMeshId { pack, index: 0 },
                skin_pose: DrawSlice3d::default(),
                tint: Color::White,
                pixel_error_target: Fx::ONE,
                mode: ClusterRenderMode::Pbr,
                cast_shadows: true,
            },
        );
        cap.capture_3d(&list, &DrawList::default(), [256, 256])
            .unwrap()
    };

    let raw = render_neural(&mut cap, Fx::ONE, 0);
    let refined = render_neural(&mut cap, Fx::ZERO, 0);
    let split = render_neural(&mut cap, Fx::ratio(1, 2), 0);
    let normals = render_neural(&mut cap, Fx::ZERO, 1);
    let bounce = render_neural(&mut cap, Fx::ZERO, 3);

    // 1. Refined neural pass measurably enhances the raw lightweight base pass across the mesh
    let mut enhanced_px = 0u64;
    for y in 70..190 {
        for x in 70..190 {
            let a = raw.pixel(x, y);
            let b = refined.pixel(x, y);
            let diff = a[0].abs_diff(b[0]) as u32
                + a[1].abs_diff(b[1]) as u32
                + a[2].abs_diff(b[2]) as u32;
            if diff > 10 {
                enhanced_px += 1;
            }
        }
    }
    assert!(
        enhanced_px > 1000,
        "expected neural radiance & micro-detail pass to visibly enhance raw base (changed px: {enhanced_px})"
    );

    // 2. Split-screen slider draws luminous divider at center x=128
    let div = split.pixel(128, 128);
    assert!(
        div[0] > 180 && div[1] > 150,
        "expected luminous split-screen divider at x=128, got {div:?}"
    );

    // 3. World normals G-buffer outputs +Z normal (blue channel dominant) on the front-facing quad
    let n_px = normals.pixel(128, 128);
    assert!(
        n_px[2] > 170,
        "expected +Z world normal (high blue) on front-facing quad, got {n_px:?}"
    );

    // 4. Isolated neural radiance bounce pass emits non-zero indirect lighting
    let b_px = bounce.pixel(128, 128);
    let b_luma = u32::from(b_px[0]) + u32::from(b_px[1]) + u32::from(b_px[2]);
    assert!(
        b_luma > 30,
        "expected non-zero reconstructed neural bounce radiance, got {b_px:?}"
    );
}

#[test]
fn restir_di_matches_naive_many_light_illumination() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    let pack = build_test_cluster_pack();
    let render_many = |cap: &mut Capturer, mode: ManyLightMode3d, frames: u32| {
        let mut last = None;
        for _ in 0..frames {
            let mut list = DrawList3d::default();
            let proj = Projection3d::Perspective {
                fov_y: Angle::from_degrees(48),
                near: Fx::ratio(1, 10),
                far: Fx::from_int(80),
            };
            list.set_camera(Camera3d::look_at(
                WorldPos3::from_units(Fx::ZERO, Fx::from_int(2), Fx::from_int(5)),
                WorldPos3::from_units(Fx::ZERO, Fx::ratio(15, 10), Fx::ZERO),
                Vec3Fx::Y,
                proj,
            ));
            list.set_environment(Environment3d {
                sky: Sky3d::Solid(Color::Rgba(Rgba::rgb(8, 12, 24))),
                ambient_intensity: Fx::ratio(5, 100),
                ..Environment3d::default()
            });
            list.set_neural_refine(NeuralRefine3d {
                enabled: true,
                split_x: Fx::ZERO,
                bounce_strength: Fx::ZERO,
                detail_strength: Fx::ZERO,
                temporal_weight: Fx::ZERO,
                debug_view: 0,
                lighting_mode: mode,
            });
            // 24 dynamic colored point lights illuminating the cluster quad!
            for i in 0..24i32 {
                let x = Fx::ratio((i % 6) * 6 - 15, 10);
                let y = Fx::ratio(8 + (i / 6) * 5, 10);
                let col = if i % 2 == 0 {
                    Color::Rgba(Rgba::rgb(255, 150, 48))
                } else {
                    Color::Rgba(Rgba::rgb(52, 232, 224))
                };
                list.push(
                    10 + i as u32,
                    DrawItem3d::Light {
                        kind: Light3dKind::Point {
                            pos: WorldPos3::from_units(x, y, Fx::ratio(16, 10)),
                            range: Fx::from_int(8),
                        },
                        color: col,
                        intensity: Fx::from_int(4),
                        shadows: false,
                    },
                );
            }
            list.push(
                2,
                DrawItem3d::ClusterMesh {
                    pose: Pose3d {
                        pos: WorldPos3::default(),
                        rot: QuatFx::IDENTITY,
                    },
                    scale: Vec3Fx::ONE,
                    mesh: ClusterMeshId { pack, index: 0 },
                    skin_pose: DrawSlice3d::default(),
                    tint: Color::White,
                    pixel_error_target: Fx::ONE,
                    mode: ClusterRenderMode::Pbr,
                    cast_shadows: false,
                },
            );
            last = Some(
                cap.capture_3d(&list, &DrawList::default(), [192, 192])
                    .unwrap(),
            );
        }
        last.unwrap()
    };

    let off = render_many(&mut cap, ManyLightMode3d::Off, 1);
    let naive = render_many(&mut cap, ManyLightMode3d::NaiveAllLights, 1);
    let restir = render_many(&mut cap, ManyLightMode3d::ReStirDi, 4);

    let avg_luma = |img: &render::readback::RgbaImage| -> u64 {
        let mut sum = 0u64;
        for y in 64..128 {
            for x in 64..128 {
                let p = img.pixel(x, y);
                sum += u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]);
            }
        }
        sum / (64 * 64)
    };
    let l_off = avg_luma(&off);
    let l_naive = avg_luma(&naive);
    let l_restir = avg_luma(&restir);
    assert!(
        l_naive > l_off + 80,
        "Naive 24-light pass must strongly illuminate dark scene (off={l_off}, naive={l_naive})"
    );
    assert!(
        l_restir > l_off + 80,
        "ReSTIR DI pass must strongly illuminate dark scene (off={l_off}, restir={l_restir})"
    );
    // ReSTIR DI should closely approximate Naive ground-truth energy within ~35% after 4 frames!
    let ratio = l_restir as f64 / (l_naive.max(1) as f64);
    assert!(
        (0.55..=1.55).contains(&ratio),
        "ReSTIR DI luminance ({l_restir}) should closely match Naive ground truth ({l_naive}), ratio={ratio:.2}"
    );
}

#[test]
fn sdf_raymarch_renders_smooth_csg_soft_shadows_sculpt_carve_and_contours() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };

    let render_sdf = |cap: &mut Capturer,
                      sculpts: Vec<SdfSculptEdit3d>,
                      debug_mode: SdfDebugMode3d,
                      with_brush: bool| {
        let mut list = DrawList3d::default();
        let proj = Projection3d::Perspective {
            fov_y: Angle::from_degrees(48),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(120),
        };
        list.set_camera(Camera3d::look_at(
            WorldPos3::from_units(Fx::ZERO, Fx::from_int(2), Fx::from_int(7)),
            WorldPos3::from_units(Fx::ZERO, Fx::ratio(18, 10), Fx::ZERO),
            Vec3Fx::Y,
            proj,
        ));
        list.set_environment(Environment3d {
            sky: Sky3d::Gradient {
                zenith: Color::Rgba(Rgba::rgb(36, 78, 156)),
                horizon: Color::Rgba(Rgba::rgb(248, 208, 162)),
                nadir: Color::Rgba(Rgba::rgb(96, 74, 54)),
            },
            ambient_intensity: Fx::ratio(32, 100),
            ..Environment3d::default()
        });
        list.push(
            1,
            DrawItem3d::Light {
                kind: Light3dKind::Directional {
                    direction: Vec3Fx::new(
                        Fx::ratio(-58, 100),
                        Fx::ratio(-52, 100),
                        Fx::ratio(-62, 100),
                    ),
                },
                color: Color::Rgba(Rgba::rgb(255, 232, 186)),
                intensity: Fx::ratio(38, 10),
                shadows: true,
            },
        );
        // Two smooth-blended organic capsules forming a zero-triangle SDF sculpture
        let prims = vec![
            SdfPrim3d {
                a: WorldPos3::from_units(Fx::ratio(-6, 10), Fx::from_int(1), Fx::ZERO),
                b: WorldPos3::from_units(Fx::ratio(6, 10), Fx::from_int(1), Fx::ZERO),
                r0: Fx::ratio(55, 100),
                r1: Fx::ratio(45, 100),
                smooth_k: Fx::ratio(22, 100),
                kind: SdfPrimKind::Capsule,
                op: SdfBoolOp::SmoothUnion,
                mat_class: SdfMatClass::ReptileHide,
                color: Color::Rgba(Rgba::rgb(96, 134, 68)),
                roughness: 155,
                emissive: Rgba::new(0, 0, 0, 0),
                emissive_strength: Fx::ZERO,
            },
            SdfPrim3d {
                a: WorldPos3::from_units(Fx::ZERO, Fx::ratio(16, 10), Fx::ZERO),
                b: WorldPos3::from_units(Fx::ZERO, Fx::ratio(16, 10), Fx::ZERO),
                r0: Fx::ratio(48, 100),
                r1: Fx::ZERO,
                smooth_k: Fx::ratio(28, 100),
                kind: SdfPrimKind::Sphere,
                op: SdfBoolOp::SmoothUnion,
                mat_class: SdfMatClass::ReptileHide,
                color: Color::Rgba(Rgba::rgb(176, 148, 92)),
                roughness: 148,
                emissive: Rgba::new(0, 0, 0, 0),
                emissive_strength: Fx::ZERO,
            },
        ];
        let groups = vec![SdfGroup3d {
            bound_center: WorldPos3::from_units(Fx::ZERO, Fx::ratio(12, 10), Fx::ZERO),
            bound_radius: Fx::from_int(2),
            first_prim: 0,
            prim_count: 2,
            tint: Color::White,
            role: 0,
        }];
        list.set_sdf_scene(SdfScene3d {
            enabled: true,
            debug_mode,
            time_sec: Fx::ONE,
            groups,
            prims,
            sculpt_edits: sculpts,
            brush_preview: if with_brush {
                Some(SdfBrushPreview3d {
                    pos: WorldPos3::from_units(Fx::from_int(2), Fx::ZERO, Fx::from_int(1)),
                    radius: Fx::ratio(12, 10),
                    color: Color::Rgba(Rgba::rgb(255, 96, 72)),
                    mode: 1,
                })
            } else {
                None
            },
            focus_pos: WorldPos3::default(),
            env_flags: 1,
            shrine_states: [0; 4],
            extra: Vec3Fx::ZERO,
        });
        cap.capture_3d(&list, &DrawList::default(), [192, 192])
            .unwrap()
    };

    let base = render_sdf(&mut cap, Vec::new(), SdfDebugMode3d::Pbr, false);
    let carved = render_sdf(
        &mut cap,
        vec![SdfSculptEdit3d {
            a: WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(2)),
            b: WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(2)),
            radius: Fx::ratio(16, 10),
            smooth_k: Fx::ratio(5, 10),
            kind: SdfPrimKind::Sphere,
            op: SdfBoolOp::SmoothSubtract,
            mat_class: SdfMatClass::Stone,
            color: Color::Rgba(Rgba::rgb(112, 58, 38)),
            roughness: 215,
            emissive: Rgba::new(0, 0, 0, 0),
            emissive_strength: Fx::ZERO,
        }],
        SdfDebugMode3d::Pbr,
        true,
    );
    let contours = render_sdf(&mut cap, Vec::new(), SdfDebugMode3d::IsoContours, false);
    let heatmap = render_sdf(&mut cap, Vec::new(), SdfDebugMode3d::StepHeatmap, false);

    // 1. Center SDF sculpture & sky render with non-trivial colors
    let sky_px = base.pixel(96, 12);
    let center_px = base.pixel(96, 96);
    assert!(
        sky_px[2] > 60 && (center_px[0] > 30 || center_px[1] > 30),
        "SDF raymarcher must render sunlit sky ({sky_px:?}) and lit SDF geometry ({center_px:?})"
    );

    // 2. Live CSG carve edit + brush visibly alters the rendered terrain pixels!
    let mut diff_sum: u64 = 0;
    for y in 96..180 {
        for x in 48..144 {
            let a = base.pixel(x, y);
            let b = carved.pixel(x, y);
            diff_sum += u64::from(a[0].abs_diff(b[0]))
                + u64::from(a[1].abs_diff(b[1]))
                + u64::from(a[2].abs_diff(b[2]));
        }
    }
    assert!(
        diff_sum > 25_000,
        "live CSG carve + brush preview must visibly deform the SDF terrain (diff={diff_sum})"
    );

    // 3. IsoContours & StepHeatmap debug modes differ visibly from PBR mode
    let mut dbg_diff: u64 = 0;
    let mut heat_diff: u64 = 0;
    for y in 60..140 {
        for x in 60..140 {
            let a = base.pixel(x, y);
            let b = contours.pixel(x, y);
            let c = heatmap.pixel(x, y);
            dbg_diff += u64::from(a[0].abs_diff(b[0]))
                + u64::from(a[1].abs_diff(b[1]))
                + u64::from(a[2].abs_diff(b[2]));
            heat_diff += u64::from(a[0].abs_diff(c[0]))
                + u64::from(a[1].abs_diff(c[1]))
                + u64::from(a[2].abs_diff(c[2]));
        }
    }
    assert!(
        dbg_diff > 20_000,
        "SDF IsoContours debug mode must differ strongly from PBR (diff={dbg_diff})"
    );
    assert!(
        heat_diff > 20_000,
        "SDF StepHeatmap debug mode must differ strongly from PBR (diff={heat_diff})"
    );
}

fn build_colored_dynamic_lnan(rgba: [u8; 4]) -> Arc<[u8]> {
    let make_vert = |p: [f32; 3]| NaniteVertex3d {
        pos: p,
        normal: [0.0, 0.0, 1.0],
        rgba_u32: u32::from_le_bytes(rgba),
        pbr_u32: u32::from_le_bytes([140, 12, 240, 16]),
        em_u32: 0,
        skin_u32: u32::from_le_bytes([0, 0, 255, 0]),
        cluster_meta: 0,
        micro_seed: 1337,
    };
    let verts = [
        make_vert([-1.0, 0.5, 0.0]),
        make_vert([1.0, 0.5, 0.0]),
        make_vert([1.0, 2.5, 0.0]),
        make_vert([-1.0, 2.5, 0.0]),
    ];
    let indices: [u32; 6] = [0, 1, 2, 0, 2, 3];
    let mut buf: Vec<u8> = Vec::new();
    buf.extend_from_slice(LNAN_MAGIC);
    buf.extend_from_slice(&LNAN_VERSION.to_le_bytes());
    buf.extend_from_slice(&1u32.to_le_bytes());
    buf.extend_from_slice(&1u32.to_le_bytes());
    buf.extend_from_slice(&1u32.to_le_bytes());
    buf.extend_from_slice(&1u32.to_le_bytes());
    buf.extend_from_slice(&2.5f32.to_le_bytes());
    buf.extend_from_slice(&LNAN_FLAG_DOUBLE_SIDED.to_le_bytes());
    for f in [
        0.0f32,
        1.5,
        0.0,
        1.45,
        0.0,
        1.5,
        0.0,
        1.45,
        0.0,
        f32::INFINITY,
    ] {
        buf.extend_from_slice(&f.to_le_bytes());
    }
    for u in [0u32, 0, 0, 4, 0, 2] {
        buf.extend_from_slice(&u.to_le_bytes());
    }
    let payload_offset = (buf.len() + 16) as u32;
    for u in [payload_offset, 4u32, 6, 1] {
        buf.extend_from_slice(&u.to_le_bytes());
    }
    buf.extend_from_slice(bytemuck::cast_slice(&verts));
    buf.extend_from_slice(bytemuck::cast_slice(&indices));
    Arc::from(buf.into_boxed_slice())
}

#[test]
fn dynamic_cluster_mesh_renders_hotswaps_skins_and_evicts_cleanly() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };

    let render_dyn =
        |cap: &mut Capturer, key: u64, blob: Arc<[u8]>, mode: ClusterRenderMode, shift_x: i32| {
            let mut list = DrawList3d::default();
            list.set_camera(Camera3d::look_at(
                WorldPos3::from_units(Fx::ZERO, Fx::from_int(2), Fx::from_int(5)),
                WorldPos3::from_units(Fx::ZERO, Fx::ratio(15, 10), Fx::ZERO),
                Vec3Fx::Y,
                Projection3d::Perspective {
                    fov_y: Angle::from_degrees(48),
                    near: Fx::ratio(1, 10),
                    far: Fx::from_int(80),
                },
            ));
            list.set_environment(Environment3d {
                sky: Sky3d::Solid(Color::Rgba(Rgba::rgb(20, 22, 28))),
                ambient_intensity: Fx::ratio(4, 10),
                ..Environment3d::default()
            });
            list.push(
                1,
                DrawItem3d::Light {
                    kind: Light3dKind::Directional {
                        direction: Vec3Fx::new(Fx::ZERO, Fx::ratio(-4, 10), Fx::from_int(-1)),
                    },
                    color: Color::White,
                    intensity: Fx::from_int(3),
                    shadows: false,
                },
            );
            let dyn_id = list.alloc_dynamic_cluster(key, blob);
            let skin_pose = if shift_x != 0 {
                let mut m = Affine3::IDENTITY;
                m.translation = Vec3Fx::new(Fx::from_int(shift_x), Fx::ZERO, Fx::ZERO);
                list.alloc_skin_pose(&[m])
            } else {
                DrawSlice3d::default()
            };
            list.push(
                2,
                DrawItem3d::DynamicClusterMesh {
                    pose: Pose3d {
                        pos: WorldPos3::default(),
                        rot: QuatFx::IDENTITY,
                    },
                    scale: Vec3Fx::ONE,
                    mesh: dyn_id,
                    skin_pose,
                    tint: Color::White,
                    pixel_error_target: Fx::ONE,
                    mode,
                    cast_shadows: true,
                },
            );
            cap.capture_3d(&list, &DrawList::default(), [160, 160])
                .unwrap()
        };

    let red_blob = build_colored_dynamic_lnan([235, 48, 38, 255]);
    let cyan_blob = build_colored_dynamic_lnan([32, 224, 240, 255]);

    let img_red = render_dyn(
        &mut cap,
        1001,
        Arc::clone(&red_blob),
        ClusterRenderMode::Pbr,
        0,
    );
    let img_cyan = render_dyn(
        &mut cap,
        1002,
        Arc::clone(&cyan_blob),
        ClusterRenderMode::Pbr,
        0,
    );
    let img_shifted = render_dyn(
        &mut cap,
        1002,
        Arc::clone(&cyan_blob),
        ClusterRenderMode::Pbr,
        3,
    );
    let img_lod = render_dyn(
        &mut cap,
        1002,
        Arc::clone(&cyan_blob),
        ClusterRenderMode::LodHeatmap,
        0,
    );

    let px_red = img_red.pixel(80, 80);
    let px_cyan = img_cyan.pixel(80, 80);
    let px_shift = img_shifted.pixel(80, 80);
    let px_lod = img_lod.pixel(80, 80);

    assert!(
        px_red[0] > px_red[2] + 60,
        "red DynamicClusterMesh must render crimson at center, got {px_red:?}"
    );
    assert!(
        px_cyan[2] > px_cyan[0] + 60,
        "hot-swapped cyan DynamicClusterMesh must immediately replace color, got {px_cyan:?}"
    );
    assert!(
        px_shift[2] < px_cyan[2].saturating_sub(40),
        "GPU skinning shift must move DynamicClusterMesh off center (center={px_cyan:?}, shifted={px_shift:?})"
    );
    assert!(
        px_lod[1] > px_lod[0] + 40,
        "LOD0 LodHeatmap must render emerald green, got {px_lod:?}"
    );

    // Exercise dynamic cache eviction (>16 distinct keys) with zero leaks or panics!
    for k in 2000u64..2019 {
        let img = render_dyn(
            &mut cap,
            k,
            Arc::clone(&cyan_blob),
            ClusterRenderMode::Pbr,
            0,
        );
        assert!(img.pixel(80, 80)[2] > 60);
    }
}

#[test]
fn debug_lines_respect_depth_occlusion_and_xray_overlay() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };

    let render_with_line = |cap: &mut Capturer, line_z: i32, xray: bool| {
        let mut list = DrawList3d::default();
        list.set_camera(Camera3d::look_at(
            WorldPos3::from_units(Fx::ZERO, Fx::from_int(2), Fx::from_int(5)),
            WorldPos3::from_units(Fx::ZERO, Fx::ratio(15, 10), Fx::ZERO),
            Vec3Fx::Y,
            Projection3d::Perspective {
                fov_y: Angle::from_degrees(48),
                near: Fx::ratio(1, 10),
                far: Fx::from_int(80),
            },
        ));
        list.set_environment(Environment3d {
            sky: Sky3d::Solid(Color::Rgba(Rgba::rgb(16, 18, 22))),
            ambient_intensity: Fx::ratio(3, 10),
            ..Environment3d::default()
        });
        let wall_blob = build_colored_dynamic_lnan([38, 38, 42, 255]);
        let dyn_id = list.alloc_dynamic_cluster(9001, wall_blob);
        list.push(
            1,
            DrawItem3d::DynamicClusterMesh {
                pose: Pose3d {
                    pos: WorldPos3::default(),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::ONE,
                mesh: dyn_id,
                skin_pose: DrawSlice3d::default(),
                tint: Color::White,
                pixel_error_target: Fx::ONE,
                mode: ClusterRenderMode::Pbr,
                cast_shadows: false,
            },
        );
        list.push_debug_line(DebugLine3d {
            a: WorldPos3::from_units(Fx::from_int(-1), Fx::ratio(15, 10), Fx::from_int(line_z)),
            b: WorldPos3::from_units(Fx::from_int(1), Fx::ratio(15, 10), Fx::from_int(line_z)),
            color: Rgba::rgb(0, 255, 255),
            xray,
        });
        cap.capture_3d(&list, &DrawList::default(), [160, 160])
            .unwrap()
    };

    let count_cyan = |img: &render::readback::RgbaImage| -> usize {
        let mut n = 0;
        for y in 65..95 {
            for x in 45..115 {
                let p = img.pixel(x, y);
                if p[1] > 160 && p[2] > 160 && p[0] < 90 {
                    n += 1;
                }
            }
        }
        n
    };

    let front_hits = count_cyan(&render_with_line(&mut cap, 1, false));
    let behind_hits = count_cyan(&render_with_line(&mut cap, -1, false));
    let xray_hits = count_cyan(&render_with_line(&mut cap, -1, true));

    assert!(
        front_hits >= 20,
        "depth-tested debug line in front of mesh must be visible (hits={front_hits})"
    );
    assert_eq!(
        behind_hits, 0,
        "depth-tested debug line behind opaque mesh must be occluded (hits={behind_hits})"
    );
    assert!(
        xray_hits >= 20,
        "X-ray debug line behind opaque mesh must draw through geometry (hits={xray_hits})"
    );
}
