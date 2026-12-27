use assets3d::L3dView;
use assets3d::extract::ModelSimData;
use assets3d::forward::AuthoredForward;
use assets3d::l3d2_meta::{L3d2MaterialMeta, L3d2Meta, L3d2SubmeshMeta, LodRange3d};
use assets3d::l3d2_morph::{L3d2CookedInput, encode_l3d2};
use assets3d::l3d2_sim::L3dSimBundle;
use assets3d::l3d2_types::{
    ChunkCodec, IndexWidth, L3d2Profile, L3dSkinnedVertex, L3dStaticVertex, VertexFormatId,
};
use assets3d::material::{MaterialAsset3d, UvTransform3d};
use fixed::{Aabb3, Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    AlphaMode3d, Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Mesh3dId, ModelPack,
    Pose3d, Primitive3d, Projection3d, Sky3d, Tonemap3d,
};
use game::render::{Quality, RenderPlan};
use game::{Color, DrawList, Rgba, View};
use render::capture::Capturer;
use render::d3::{CapturePass3d, encode_qtangent_render, select_lod_index};
use render_core::game_frame::GameFrame;

fn fx(v: f32) -> Fx {
    Fx((v * 65536.0).round() as i32)
}

fn wp(x: f32, y: f32, z: f32) -> WorldPos3 {
    WorldPos3::from_units(fx(x), fx(y), fx(z))
}

fn sim_data() -> ModelSimData {
    ModelSimData {
        authored_forward: AuthoredForward::NegZ,
        bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::splat(Fx::from_int(3))),
        sockets: Vec::new(),
        equipment_sets: Vec::new(),
        submesh_groups: vec![0],
        colliders: Vec::new(),
    }
}

fn build_lod_blob(profile: L3d2Profile, skinned: bool, with_lods: bool) -> Vec<u8> {
    let qt = encode_qtangent_render([0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0]);
    // Put LOD2 slightly in front (+0.25 Z) so Wireframe depth prepass must force LOD0.
    let quad_specs = [(1.5f32, 0.0f32), (0.8, 0.0), (0.3, 0.25)];
    let mut vertex_bytes = Vec::new();
    let mut indices_u16: Vec<u16> = Vec::new();
    for &(hw, z) in &quad_specs {
        let base = (vertex_bytes.len() / if skinned { 44 } else { 32 }) as u16;
        let corners = [
            ([-hw, -0.8, z], [0.0, 1.0]),
            ([hw, -0.8, z], [1.0, 1.0]),
            ([hw, 0.8, z], [1.0, 0.0]),
            ([-hw, 0.8, z], [0.0, 0.0]),
        ];
        for (p, uv) in corners {
            if skinned {
                let v = L3dSkinnedVertex {
                    pos: p.map(f32::to_bits),
                    qtangent: qt,
                    color: [255; 4],
                    uv0: uv.map(f32::to_bits),
                    joints: [0; 4],
                    weights: [0xFFFF, 0, 0, 0],
                };
                vertex_bytes.extend_from_slice(bytemuck::bytes_of(&v));
            } else {
                let v = L3dStaticVertex {
                    pos: p.map(f32::to_bits),
                    qtangent: qt,
                    color: [255; 4],
                    uv0: uv.map(f32::to_bits),
                };
                vertex_bytes.extend_from_slice(bytemuck::bytes_of(&v));
            }
        }
        indices_u16.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    let lods = if with_lods {
        vec![
            LodRange3d {
                index_offset: 0,
                index_count: 6,
                max_screen_error_px: 0,
                min_distance_fx: Fx::ZERO,
            },
            LodRange3d {
                index_offset: 6,
                index_count: 6,
                max_screen_error_px: 2,
                min_distance_fx: Fx::from_int(12),
            },
            LodRange3d {
                index_offset: 12,
                index_count: 6,
                max_screen_error_px: 5,
                min_distance_fx: Fx::from_int(26),
            },
        ]
    } else {
        indices_u16.truncate(6);
        vec![LodRange3d {
            index_offset: 0,
            index_count: 6,
            max_screen_error_px: 0,
            min_distance_fx: Fx::ZERO,
        }]
    };
    let vertex_format = if skinned {
        VertexFormatId::Skinned44
    } else {
        VertexFormatId::Static32
    };
    let mat = MaterialAsset3d {
        base_color: Rgba::new(220, 190, 120, 255),
        metallic: 0,
        roughness: 200,
        emissive: Rgba::new(0, 0, 0, 255),
        emissive_strength: Fx::ZERO,
        alpha_mode: AlphaMode3d::Opaque,
        double_sided: true,
        unlit: false,
        uv_transform: UvTransform3d::default(),
        base_color_tex: None,
        normal_tex: None,
        metallic_roughness_tex: None,
        occlusion_tex: None,
        emissive_tex: None,
    };
    encode_l3d2(&L3d2CookedInput {
        profile,
        render_fingerprint: [profile as u8 ^ u8::from(with_lods) ^ (u8::from(skinned) << 2); 32],
        sim: L3dSimBundle {
            sim_fingerprint: [7; 32],
            sim: sim_data(),
            skins: Vec::new(),
            clips: Vec::new(),
            morph_count: 0,
            default_morph_weights: Vec::new(),
        },
        meta: L3d2Meta {
            submeshes: vec![L3d2SubmeshMeta {
                name: "lod_quad".to_owned(),
                part_order: None,
                group: 0,
                material: Some(0),
                skin: None,
                bone_palette: if skinned { vec![0] } else { Vec::new() },
                vertex_format,
                vertex_offset: 0,
                vertex_count: 12,
                index_width: IndexWidth::U16,
                index_byte_offset: 0,
                lods,
                morph_names: Vec::new(),
                default_morph_weights: Vec::new(),
            }],
            materials: vec![L3d2MaterialMeta {
                mat,
                normal_is_rg: false,
                mr_is_rg: false,
            }],
            textures: Vec::new(),
        },
        vertex_bytes,
        index_bytes: bytemuck::cast_slice(&indices_u16).to_vec(),
        morphs: Vec::new(),
        tex_bytes: Vec::new(),
        debug_edges: None,
        geometry_codec: ChunkCodec::Raw,
        tex_codec: ChunkCodec::Raw,
    })
    .expect("encode lod l3d2")
}

fn leak_pack(blob: Vec<u8>) -> &'static ModelPack {
    let leaked: &'static [u8] = Box::leak(blob.into_boxed_slice());
    let blobs: &'static [&'static [u8]] = Box::leak(vec![leaked].into_boxed_slice());
    Box::leak(Box::new(ModelPack { blobs }))
}

fn scene_at(mesh: Mesh3dId, skinned: bool, cam_z: f32) -> DrawList3d {
    let mut list = DrawList3d::default();
    list.set_camera(Camera3d::look_at(
        wp(0.0, 0.0, cam_z),
        wp(0.0, 0.0, 0.0),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(50),
        },
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Black),
        fog: None,
        ambient_intensity: Fx::ratio(1, 2),
        tonemap: Tonemap3d::None,
    });
    list.push(
        1,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::from_int(-1), Fx::ZERO, Fx::from_int(-1)),
            },
            color: Color::White,
            intensity: Fx::ratio(5, 2),
            shadows: true,
        },
    );
    if skinned {
        let bone = Affine3::from_trs(Vec3Fx::ZERO, QuatFx::IDENTITY, Vec3Fx::ONE);
        let skin_pose = list.push_skin_pose(&[bone]);
        let morph_weights = list.push_morph_weights(&[]);
        list.push(
            2,
            DrawItem3d::SkinnedMesh {
                pose: Pose3d::default(),
                scale: Vec3Fx::ONE,
                mesh,
                group_mask: u64::MAX,
                skin_pose,
                morph_weights,
                material_override: None,
                cast_shadows: true,
            },
        );
    } else {
        list.push(
            2,
            DrawItem3d::Mesh {
                pose: Pose3d::default(),
                scale: Vec3Fx::ONE,
                mesh,
                submesh: None,
                material_override: None,
                cast_shadows: true,
            },
        );
    }
    list.push(
        3,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: wp(0.0, 0.0, -2.0),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::new(Fx::from_int(12), Fx::from_int(6), Fx::ratio(1, 5)),
            shape: Primitive3d::Box,
            material: game::d3::Material3d::pbr(Color::Rgba(Rgba::new(160, 170, 220, 255))),
            cast_shadows: false,
        },
    );
    list
}

fn capture_with_quality(
    cap: &mut Capturer,
    list: &DrawList3d,
    size: [u32; 2],
    quality: Quality,
) -> render::readback::RgbaImage {
    let mut plan = RenderPlan::default();
    plan.quality(quality);
    let view = View {
        center: fixed::WorldPos::default(),
        half_height: Fx::from_int(10),
    };
    let d2 = DrawList::default();
    let frame = GameFrame::still_3d(&d2, list, &plan, view, None, 255, 0, 60);
    cap.capture_frame(&frame, size).expect("capture frame").0
}

fn count_lit_center_row(img: &render::readback::RgbaImage) -> usize {
    let y = (img.height / 2) as usize;
    let w = img.width as usize;
    (0..w)
        .filter(|&x| {
            let o = (y * w + x) * 4;
            // Warm gold quad has R > B; bright blue receiver has B > R.
            img.pixels[o] > img.pixels[o + 2].saturating_add(20) && img.pixels[o] > 80
        })
        .count()
}

fn count_shadowed_receiver(img: &render::readback::RgbaImage, xs: std::ops::Range<usize>) -> usize {
    let y = (img.height / 2) as usize;
    let w = img.width as usize;
    xs.filter(|&x| {
        let o = (y * w + x) * 4;
        // Unshadowed receiver is bright blue (B >= 150); shadowed receiver drops to near black.
        img.pixels[o + 2] < 120
    })
    .count()
}

fn id_row_span(ids: &render::d3::IdReadback, target: u32) -> (usize, usize, usize) {
    let y = (ids.image.height / 2) as usize;
    let w = ids.image.width as usize;
    let mut min_x = usize::MAX;
    let mut max_x = 0usize;
    let mut count = 0usize;
    for x in 0..w {
        if ids.ids[y * w + x] == Some(target) {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            count += 1;
        }
    }
    (min_x, max_x, count)
}

#[test]
fn select_lod_index_respects_distance_resolution_quality_and_empty_ranges() {
    assert_eq!(select_lod_index(&[], 10.0, 720.0, false), 0);
    let single = [LodRange3d {
        index_offset: 0,
        index_count: 12,
        max_screen_error_px: 0,
        min_distance_fx: Fx::ZERO,
    }];
    assert_eq!(select_lod_index(&single, 0.0, 720.0, false), 0);
    assert_eq!(select_lod_index(&single, 500.0, 180.0, true), 0);

    let lods = [
        LodRange3d {
            index_offset: 0,
            index_count: 120,
            max_screen_error_px: 0,
            min_distance_fx: Fx::ZERO,
        },
        LodRange3d {
            index_offset: 120,
            index_count: 60,
            max_screen_error_px: 2,
            min_distance_fx: Fx::from_int(4),
        },
        LodRange3d {
            index_offset: 180,
            index_count: 30,
            max_screen_error_px: 6,
            min_distance_fx: Fx::from_int(10),
        },
    ];
    assert_eq!(select_lod_index(&lods, 0.0, 720.0, false), 0);
    assert_eq!(select_lod_index(&lods, 3.99, 720.0, false), 0);
    assert_eq!(select_lod_index(&lods, 4.0, 720.0, false), 1);
    assert_eq!(select_lod_index(&lods, -4.5, 720.0, false), 1);
    assert_eq!(select_lod_index(&lods, 9.99, 720.0, false), 1);
    assert_eq!(select_lod_index(&lods, 10.0, 720.0, false), 2);
    assert_eq!(select_lod_index(&lods, 50.0, 720.0, false), 2);

    // Reduced quality switches at 0.6x threshold (2.4 and 6.0).
    assert_eq!(select_lod_index(&lods, 2.39, 720.0, true), 0);
    assert_eq!(select_lod_index(&lods, 2.41, 720.0, true), 1);
    assert_eq!(select_lod_index(&lods, 5.99, 720.0, true), 1);
    assert_eq!(select_lod_index(&lods, 6.01, 720.0, true), 2);

    // Half reference projection scale doubles effective distance.
    assert_eq!(select_lod_index(&lods, 2.0, 360.0, false), 1);
    assert_eq!(select_lod_index(&lods, 5.0, 360.0, false), 2);

    // Non-finite inputs and empty intermediate LODs stay safe.
    assert_eq!(select_lod_index(&lods, f32::NAN, 720.0, false), 0);
    assert_eq!(select_lod_index(&lods, 5.0, 0.0, false), 1);
    let with_empty = [
        lods[0],
        LodRange3d {
            index_offset: 120,
            index_count: 0,
            max_screen_error_px: 2,
            min_distance_fx: Fx::from_int(4),
        },
        lods[2],
    ];
    assert_eq!(select_lod_index(&with_empty, 5.0, 720.0, false), 0);
    assert_eq!(select_lod_index(&with_empty, 11.0, 720.0, false), 2);
}

#[test]
fn multi_lod_l3d2_renders_color_shadow_and_aovs_with_invariant_sim_hashes() {
    let profiles = [
        L3d2Profile::Portable,
        L3d2Profile::DesktopBc,
        L3d2Profile::MobileEtc2,
    ];
    let mut ref_sha = None;
    let mut ref_bundle = None;
    for profile in profiles {
        for with_lods in [false, true] {
            let blob = build_lod_blob(profile, false, with_lods);
            let view = L3dView::parse(&blob).expect("parse l3d2");
            view.verify_full_sha256().expect("sha ok");
            let bundle = L3dSimBundle::decode(&blob).expect("sim bundle");
            if let Some(expected_sha) = ref_sha {
                assert_eq!(view.header().sim_sha256, expected_sha);
            } else {
                ref_sha = Some(view.header().sim_sha256);
            }
            if let Some(expected_bundle) = ref_bundle.as_ref() {
                assert_eq!(&bundle, expected_bundle);
            } else {
                ref_bundle = Some(bundle);
            }
        }
    }

    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    let size = [256, 256];
    let static_pack = leak_pack(build_lod_blob(L3d2Profile::Portable, false, true));
    let static_lod0_pack = leak_pack(build_lod_blob(L3d2Profile::Portable, false, false));
    let skinned_pack = leak_pack(build_lod_blob(L3d2Profile::Portable, true, true));
    let skinned_lod0_pack = leak_pack(build_lod_blob(L3d2Profile::Portable, true, false));

    for (label, pack, lod0_pack, skinned) in [
        ("static", static_pack, static_lod0_pack, false),
        ("skinned", skinned_pack, skinned_lod0_pack, true),
    ] {
        let mesh = Mesh3dId { pack, index: 0 };
        let l_near = scene_at(mesh, skinned, 2.0);
        let l_mid = scene_at(mesh, skinned, 5.0);
        let l_far = scene_at(mesh, skinned, 10.0);

        let full_near = capture_with_quality(&mut cap, &l_near, size, Quality::Full);
        let full_mid = capture_with_quality(&mut cap, &l_mid, size, Quality::Full);
        let red_mid = capture_with_quality(&mut cap, &l_mid, size, Quality::Reduced);
        let full_far = capture_with_quality(&mut cap, &l_far, size, Quality::Full);

        let px_near = count_lit_center_row(&full_near);
        let px_mid_full = count_lit_center_row(&full_mid);
        let px_mid_red = count_lit_center_row(&red_mid);
        let px_far = count_lit_center_row(&full_far);
        assert!(px_near > 200, "{label} near={px_near}");
        assert!(
            px_mid_full > px_mid_red * 2 && px_mid_red >= 18,
            "{label} mid_full={px_mid_full} mid_red={px_mid_red}"
        );
        assert!(px_far >= 8 && px_far < px_mid_red, "{label} far={px_far}");

        for (tag, list, expect_min, expect_max) in [
            ("near", &l_near, 200, 256),
            ("mid", &l_mid, 55, 90),
            ("far", &l_far, 8, 22),
        ] {
            let depth = cap.capture_depth_3d(list, size).expect("depth");
            assert!(
                depth.depth_metres.iter().any(|&d| d < depth.far - 1.0),
                "{label} {tag} depth missing"
            );
            let norm = cap
                .capture_pass_3d(list, &DrawList::default(), size, CapturePass3d::WorldNormal)
                .expect("normal");
            assert!(
                norm.pixels.chunks_exact(4).any(|p| p[2] > 200),
                "{label} {tag} normal missing"
            );
            let ids = cap.capture_ids_3d(list, size).expect("ids");
            let (_, _, id_px) = id_row_span(&ids, 2);
            assert!(
                id_px >= expect_min && id_px <= expect_max,
                "{label} {tag} id_px={id_px} expected {expect_min}..={expect_max}"
            );
        }

        // Shadow map switches to LOD2 at far distance (shorter shadow on receiver left of quad).
        let l_far_lod0 = scene_at(
            Mesh3dId {
                pack: lod0_pack,
                index: 0,
            },
            skinned,
            10.0,
        );
        let far_lod0_img = capture_with_quality(&mut cap, &l_far_lod0, size, Quality::Full);
        let sh_lod0 = count_shadowed_receiver(&far_lod0_img, 60..92);
        let sh_lod2 = count_shadowed_receiver(&full_far, 60..92);
        assert!(
            sh_lod0 >= 20 && sh_lod0 > sh_lod2 * 2,
            "{label} shadow footprint did not shrink with LOD2: lod0={sh_lod0} lod2={sh_lod2}"
        );

        // Wireframe forces LOD0 for depth prepass too so non-coplanar LOD2 cannot occlude LOD0 diagonal.
        let wire = cap
            .capture_pass_3d(&l_far, &DrawList::default(), size, CapturePass3d::Wireframe)
            .expect("wireframe");
        let mid_y = (size[1] / 2) as usize;
        let w = size[0] as usize;
        let has_outer_lod0_edge = (85..112).any(|x| wire.pixels[(mid_y * w + x) * 4] > 200);
        let has_center_lod0_diag = (126..=130).any(|x| wire.pixels[(mid_y * w + x) * 4] > 200);
        assert!(
            has_outer_lod0_edge,
            "{label} wireframe did not keep LOD0 edges"
        );
        assert!(
            has_center_lod0_diag,
            "{label} non-coplanar LOD2 occluded LOD0 wireframe diagonal"
        );
    }
}
