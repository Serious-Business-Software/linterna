use assets3d::extract::ModelSimData;
use assets3d::forward::AuthoredForward;
use assets3d::l3d2_types::{L3dSkinnedVertex, L3dStaticVertex, VertexFormatId};
use assets3d::material::{DecodedTexture3d, MaterialAsset3d, UvTransform3d};
use assets3d::model::ModelAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use fixed::{Aabb3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    AlphaMode3d, Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Mesh3dId, ModelPack,
    Pose3d, Projection3d, Sky3d, Tonemap3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::skin::SKIN_WGSL;
use render::d3::{
    AOV_3D_WGSL, CameraUniform3d, CapturePass3d, DrawUniform3d, LightsEnvUniform3d,
    PBR_TEXTURED_WGSL, SHADOW_3D_WGSL, SkinUniform3d, compact_model_vertex_layout,
    compact_skin_vertex_layout, encode_qtangent_render, model_vertex_layout_3d,
};
use render::gpu::Gpu;
use wgpu::util::{BufferInitDescriptor, DeviceExt};

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm3(v: [f32; 3]) -> [f32; 3] {
    let l = dot3(v, v).sqrt();
    [v[0] / l, v[1] / l, v[2] / l]
}

fn decode_qtangent_wgsl_mirror(q: [i16; 4]) -> ([f32; 3], [f32; 4]) {
    let qf = q.map(|c| (f32::from(c) / 32767.0).clamp(-1.0, 1.0));
    let len = qf.iter().map(|c| c * c).sum::<f32>().sqrt();
    let [x, y, z, w] = qf.map(|c| c / len);
    let n = [
        2.0 * (x * z + w * y),
        2.0 * (y * z - w * x),
        1.0 - 2.0 * (x * x + y * y),
    ];
    let t = [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + w * z),
        2.0 * (x * z - w * y),
    ];
    let handedness = if qf[3] >= 0.0 { 1.0 } else { -1.0 };
    (n, [t[0], t[1], t[2], handedness])
}

fn angle_deg(a: [f32; 3], b: [f32; 3]) -> f32 {
    dot3(norm3(a), norm3(b))
        .clamp(-1.0, 1.0)
        .acos()
        .to_degrees()
}

fn wp(x: f32, y: f32, z: f32) -> WorldPos3 {
    let f = |v: f32| Fx((v * 65536.0).round() as i32);
    WorldPos3::from_units(f(x), f(y), f(z))
}

fn luma(p: [u8; 4]) -> u32 {
    u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2])
}

fn quad_l3d1(
    normal: [f32; 3],
    tangent: [f32; 4],
    normal_rgba: Option<[u8; 4]>,
    skinned: bool,
) -> &'static [u8] {
    let v = |p: [f32; 3], uv: [f32; 2]| L3dVertexWords {
        pos: p.map(f32::to_bits),
        normal: normal.map(f32::to_bits),
        uv0: uv.map(f32::to_bits),
        tangent: tangent.map(f32::to_bits),
        color_rgba8: 0xFFFF_FFFF,
        uv1: uv.map(f32::to_bits),
        joints_u8x4: 0,
        weights_unorm16x4: if skinned { [65535, 0] } else { [0, 0] },
    };
    let (materials, textures) = if let Some(n_px) = normal_rgba {
        (
            vec![MaterialAsset3d {
                base_color: Rgba::new(255, 255, 255, 255),
                metallic: 0,
                roughness: 230,
                emissive: Rgba::new(0, 0, 0, 255),
                emissive_strength: Fx::ZERO,
                alpha_mode: AlphaMode3d::Opaque,
                double_sided: false,
                unlit: false,
                uv_transform: UvTransform3d::default(),
                base_color_tex: None,
                normal_tex: Some(0),
                metallic_roughness_tex: None,
                occlusion_tex: None,
                emissive_tex: None,
            }],
            vec![DecodedTexture3d {
                width: 1,
                height: 1,
                rgba: n_px.to_vec(),
            }],
        )
    } else {
        (Vec::new(), Vec::new())
    };
    let model = ModelAsset3d {
        fingerprint: [5u8; 32],
        sim: ModelSimData {
            authored_forward: AuthoredForward::NegZ,
            bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::ONE),
            sockets: Vec::new(),
            equipment_sets: Vec::new(),
            submesh_groups: vec![0],
            colliders: Vec::new(),
        },
        submeshes: vec![SubmeshAsset3d {
            name: "quad".to_owned(),
            part_order: None,
            group: 0,
            material: if normal_rgba.is_some() { Some(0) } else { None },
            skin: None,
            bone_palette: if skinned { vec![0] } else { Vec::new() },
            vertices: vec![
                v([-1.0, -1.0, 0.0], [0.0, 1.0]),
                v([1.0, -1.0, 0.0], [1.0, 1.0]),
                v([1.0, 1.0, 0.0], [1.0, 0.0]),
                v([-1.0, 1.0, 0.0], [0.0, 0.0]),
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            morph_targets: Vec::new(),
            default_morph_weights: Vec::new(),
        }],
        materials,
        textures,
        skins: Vec::new(),
        clips: Vec::new(),
    };
    Box::leak(model.encode_l3d().into_boxed_slice())
}

#[test]
fn portable_violations_empty_for_all_3d_shaders() {
    for (name, src) in [
        ("PBR_TEXTURED_WGSL", PBR_TEXTURED_WGSL),
        ("SKIN_WGSL", SKIN_WGSL),
        ("AOV_3D_WGSL", AOV_3D_WGSL),
        ("SHADOW_3D_WGSL", SHADOW_3D_WGSL),
    ] {
        let v = render::shader::portable_violations(src);
        assert!(v.is_empty(), "{name} portable violations: {v:?}");
    }
}

#[test]
fn encode_qtangent_render_preserves_accuracy_and_handedness() {
    let frames: [([f32; 3], [f32; 3]); 10] = [
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0]),
        ([0.0, 0.0, -1.0], [1.0, 0.0, 0.0]),
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
        ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0]),
        ([1.0, 1.0, 1.0], [1.0, -1.0, 0.0]),
        ([0.3, -0.7, 0.65], [0.9, 0.3, -0.1]),
        ([-0.8, 0.2, -0.56], [0.1, 0.99, 0.1]),
    ];
    for (raw_n, raw_t) in frames {
        let n = norm3(raw_n);
        let proj = dot3(n, raw_t);
        let t = norm3([
            raw_t[0] - n[0] * proj,
            raw_t[1] - n[1] * proj,
            raw_t[2] - n[2] * proj,
        ]);
        for h in [1.0f32, -1.0] {
            let q = encode_qtangent_render(n, [t[0], t[1], t[2], h]);
            let (dn, dt) = decode_qtangent_wgsl_mirror(q);
            let n_err = angle_deg(n, dn);
            let t_err = angle_deg(t, [dt[0], dt[1], dt[2]]);
            assert!(n_err < 0.05, "normal err {n_err} deg for n={n:?} h={h}");
            assert!(t_err < 0.05, "tangent err {t_err} deg for t={t:?} h={h}");
            assert_eq!(dt[3], h, "handedness mismatch for n={n:?} t={t:?} h={h}");
            let b = cross3(dn, [dt[0], dt[1], dt[2]]);
            assert!((dot3(b, b) - 1.0).abs() < 1e-3);
        }
    }
    // 180-degree rotation around X: T=(1,0,0), B=(0,-1,0), N=(0,0,-1) => q.w ≈ 0 clamped to ±1.
    let q_pos = encode_qtangent_render([0.0, 0.0, -1.0], [1.0, 0.0, 0.0, 1.0]);
    let q_neg = encode_qtangent_render([0.0, 0.0, -1.0], [1.0, 0.0, 0.0, -1.0]);
    assert!(q_pos[3] >= 1 && q_pos[3].abs() <= 2, "q_pos={q_pos:?}");
    assert!(q_neg[3] <= -1 && q_neg[3].abs() <= 2, "q_neg={q_neg:?}");
    assert_eq!(decode_qtangent_wgsl_mirror(q_pos).1[3], 1.0);
    assert_eq!(decode_qtangent_wgsl_mirror(q_neg).1[3], -1.0);
}

#[test]
fn compact_vertex_layouts_match_assets3d_strides() {
    assert_eq!(model_vertex_layout_3d().array_stride, 72);
    assert_eq!(
        compact_model_vertex_layout(VertexFormatId::Static32).array_stride,
        32
    );
    assert_eq!(
        compact_model_vertex_layout(VertexFormatId::StaticUv1_40).array_stride,
        40
    );
    assert_eq!(
        compact_model_vertex_layout(VertexFormatId::Skinned44).array_stride,
        44
    );
    assert_eq!(
        compact_model_vertex_layout(VertexFormatId::SkinnedUv1_52).array_stride,
        52
    );
    assert!(compact_skin_vertex_layout(VertexFormatId::Static32).is_none());
    assert!(compact_skin_vertex_layout(VertexFormatId::StaticUv1_40).is_none());
    assert_eq!(
        compact_skin_vertex_layout(VertexFormatId::Skinned44)
            .unwrap()
            .array_stride,
        44
    );
    assert_eq!(
        compact_skin_vertex_layout(VertexFormatId::SkinnedUv1_52)
            .unwrap()
            .array_stride,
        52
    );
}

#[test]
fn l3d1_adapter_preserves_mirrored_tangent_handedness_and_aovs() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    let n_up = [128, 240, 160, 255];
    let rh = quad_l3d1([0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0], Some(n_up), false);
    let lh = quad_l3d1([0.0, 0.0, 1.0], [1.0, 0.0, 0.0, -1.0], Some(n_up), false);
    let sk = quad_l3d1([0.0, 0.0, 1.0], [1.0, 0.0, 0.0, -1.0], Some(n_up), true);
    let blobs: &'static [&'static [u8]] = Box::leak(vec![rh, lh, sk].into_boxed_slice());
    let pack: &'static ModelPack = Box::leak(Box::new(ModelPack { blobs }));

    let mut list = DrawList3d::default();
    list.set_camera(Camera3d::look_at(
        wp(0.0, 0.0, 3.8),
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
        ambient_intensity: Fx::ZERO,
        fog: None,
        tonemap: Tonemap3d::None,
    });
    list.push(
        10,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::ZERO, Fx::from_int(-1), Fx::ratio(-1, 5)),
            },
            color: Color::White,
            intensity: Fx::from_int(2),
            shadows: false,
        },
    );
    list.push(
        1,
        DrawItem3d::Mesh {
            pose: Pose3d {
                pos: wp(-1.1, 0.0, 0.0),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::ONE,
            mesh: Mesh3dId { pack, index: 0 },
            submesh: None,
            material_override: None,
            cast_shadows: false,
        },
    );
    list.push(
        2,
        DrawItem3d::Mesh {
            pose: Pose3d {
                pos: wp(1.1, 0.0, 0.0),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::ONE,
            mesh: Mesh3dId { pack, index: 1 },
            submesh: None,
            material_override: None,
            cast_shadows: false,
        },
    );
    let img = cap
        .capture_3d(&list, &DrawList::default(), [128, 64])
        .unwrap();
    let rh_l = luma(img.pixel(40, 32));
    let lh_l = luma(img.pixel(88, 32));
    assert!(
        rh_l > lh_l + 60,
        "mirrored tangent.w=-1 must flip normal-map +Y to -Y: rh={rh_l} lh={lh_l}"
    );

    let normals = cap
        .capture_pass_3d(
            &list,
            &DrawList::default(),
            [128, 64],
            CapturePass3d::WorldNormal,
        )
        .unwrap();
    let pn = normals.pixel(40, 32);
    assert!(
        pn[2] > 230 && pn[3] == 255,
        "expected +Z AOV normal, got {pn:?}"
    );

    let mut slist = DrawList3d::default();
    slist.set_camera(Camera3d::look_at(
        wp(0.0, 0.0, 3.0),
        wp(0.0, 0.0, 0.0),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(50),
        },
    ));
    let bones = slist.push_skin_pose(&[fixed::Affine3::IDENTITY]);
    let mw = slist.push_morph_weights(&[]);
    slist.push(
        3,
        DrawItem3d::SkinnedMesh {
            pose: Pose3d::default(),
            scale: Vec3Fx::ONE,
            mesh: Mesh3dId { pack, index: 2 },
            group_mask: u64::MAX,
            skin_pose: bones,
            morph_weights: mw,
            material_override: None,
            cast_shadows: false,
        },
    );
    let snorm = cap
        .capture_pass_3d(
            &slist,
            &DrawList::default(),
            [64, 64],
            CapturePass3d::WorldNormal,
        )
        .unwrap();
    let spn = snorm.pixel(32, 32);
    assert!(
        spn[2] > 230 && spn[3] == 255,
        "expected skinned +Z AOV normal, got {spn:?}"
    );
}

fn render_2ch_sample(
    skinned: bool,
    light_dir: [f32; 4],
    n_rg: [u8; 4],
    mr_rg: [u8; 4],
    tex_flags: [f32; 4],
) -> u32 {
    let gpu = Gpu::new_headless().expect("headless gpu");
    let dev = &gpu.device;
    let q = encode_qtangent_render([0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0]);
    let q_pos = |x: f32, y: f32| [x.to_bits(), y.to_bits(), 0.0f32.to_bits()];
    let vb_bytes: Vec<u8> = if skinned {
        let mk = |x: f32, y: f32, u: f32, v: f32| L3dSkinnedVertex {
            pos: q_pos(x, y),
            qtangent: q,
            color: [255; 4],
            uv0: [u.to_bits(), v.to_bits()],
            joints: [0; 4],
            weights: [65535, 0, 0, 0],
        };
        let verts = [
            mk(-1.0, -1.0, 0.0, 1.0),
            mk(1.0, -1.0, 1.0, 1.0),
            mk(1.0, 1.0, 1.0, 0.0),
            mk(-1.0, 1.0, 0.0, 0.0),
        ];
        bytemuck::cast_slice(&verts).to_vec()
    } else {
        let mk = |x: f32, y: f32, u: f32, v: f32| L3dStaticVertex {
            pos: q_pos(x, y),
            qtangent: q,
            color: [255; 4],
            uv0: [u.to_bits(), v.to_bits()],
        };
        let verts = [
            mk(-1.0, -1.0, 0.0, 1.0),
            mk(1.0, -1.0, 1.0, 1.0),
            mk(1.0, 1.0, 1.0, 0.0),
            mk(-1.0, 1.0, 0.0, 0.0),
        ];
        bytemuck::cast_slice(&verts).to_vec()
    };
    let vb = dev.create_buffer_init(&BufferInitDescriptor {
        label: Some("qt_vb"),
        contents: &vb_bytes,
        usage: wgpu::BufferUsages::VERTEX,
    });
    let ib = dev.create_buffer_init(&BufferInitDescriptor {
        label: Some("qt_ib"),
        contents: bytemuck::cast_slice(&[0u16, 1, 2, 0, 2, 3]),
        usage: wgpu::BufferUsages::INDEX,
    });
    let id = [
        [1.0f32, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let cam = CameraUniform3d {
        view_proj: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, -1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
        cam_rot: id,
        params: [0.0; 4],
    };
    let mut env = LightsEnvUniform3d {
        dir_hemi: [[0.0; 4]; 4],
        point_pos: [[0.0; 4]; 8],
        point_color: [[0.0; 4]; 8],
        spot_dir: [[0.0; 4]; 8],
        spot_extra: [[0.0; 4]; 8],
        fog_sky: [[0.0; 4]; 5],
        shadow_vp: id,
        shadow_params: [0.0; 4],
    };
    env.dir_hemi[0] = light_dir;
    env.dir_hemi[1] = [1.0, 1.0, 1.0, 1.5];
    let draw = DrawUniform3d {
        model: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, -0.5, 1.0],
        ],
        normal_cols: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ],
        base_color: [1.0; 4],
        emissive: [0.0; 4],
        params: [1.0, 1.0, 0.5, 0.0],
        uv_mat: [1.0, 0.0, 0.0, 1.0],
        uv_off: [0.0, 0.0, 0.0, -1.0],
        tex_flags,
        _pad: [[0.0; 4]; 3],
    };
    let ubo = |b: &[u8]| {
        dev.create_buffer_init(&BufferInitDescriptor {
            label: Some("qt_ubo"),
            contents: b,
            usage: wgpu::BufferUsages::UNIFORM,
        })
    };
    let (cam_b, env_b, draw_b, skin_b) = (
        ubo(bytemuck::bytes_of(&cam)),
        ubo(bytemuck::bytes_of(&env)),
        ubo(bytemuck::bytes_of(&draw)),
        ubo(bytemuck::bytes_of(&SkinUniform3d::default())),
    );
    let tex1 = |rgba: [u8; 4]| {
        let t = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("qt_t"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            t.as_image_copy(),
            &rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        t.create_view(&Default::default())
    };
    let white = tex1([255, 255, 255, 255]);
    let black = tex1([0, 0, 0, 255]);
    let n_v = tex1(n_rg);
    let mr_v = tex1(mr_rg);
    let sh_t = dev.create_texture(&wgpu::TextureDescriptor {
        label: Some("qt_sh"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth24Plus,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let sh_v = sh_t.create_view(&Default::default());
    let sh_s = dev.create_sampler(&wgpu::SamplerDescriptor {
        compare: Some(wgpu::CompareFunction::LessEqual),
        ..Default::default()
    });
    let mat_s = dev.create_sampler(&Default::default());
    let buf_e = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let bgl0 = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[buf_e(0), buf_e(1)],
    });
    let bgl1_e = if skinned {
        vec![buf_e(0), buf_e(1)]
    } else {
        vec![buf_e(0)]
    };
    let bgl1 = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &bgl1_e,
    });
    let bgl2 = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                count: None,
            },
        ],
    });
    let t_e = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    let bgl3 = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[
            t_e(0),
            t_e(1),
            t_e(2),
            t_e(3),
            t_e(4),
            wgpu::BindGroupLayoutEntry {
                binding: 5,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let bg0 = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &bgl0,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: cam_b.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: env_b.as_entire_binding(),
            },
        ],
    });
    let bg1_e = if skinned {
        vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: draw_b.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: skin_b.as_entire_binding(),
            },
        ]
    } else {
        vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: draw_b.as_entire_binding(),
        }]
    };
    let bg1 = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &bgl1,
        entries: &bg1_e,
    });
    let bg2 = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &bgl2,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&sh_v),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sh_s),
            },
        ],
    });
    let bg3 = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &bgl3,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&white),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&n_v),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&mr_v),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&white),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&black),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::Sampler(&mat_s),
            },
        ],
    });
    let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(&bgl0), Some(&bgl1), Some(&bgl2), Some(&bgl3)],
        immediate_size: 0,
    });
    let sh = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(
            if skinned {
                SKIN_WGSL
            } else {
                PBR_TEXTURED_WGSL
            }
            .into(),
        ),
    });
    let vbl = if skinned {
        compact_skin_vertex_layout(VertexFormatId::Skinned44).unwrap()
    } else {
        compact_model_vertex_layout(VertexFormatId::Static32)
    };
    let bufs = [Some(vbl)];
    let tgts = [Some(wgpu::TextureFormat::Rgba8Unorm.into())];
    let pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(&pl),
        vertex: wgpu::VertexState {
            module: &sh,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &bufs,
        },
        fragment: Some(wgpu::FragmentState {
            module: &sh,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &tgts,
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    let tgt = dev.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: 9,
            height: 9,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let tv = tgt.create_view(&Default::default());
    let rb = dev.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 256 * 9,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = dev.create_command_encoder(&Default::default());
    {
        let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &tv,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        p.set_pipeline(&pipe);
        p.set_bind_group(0, &bg0, &[]);
        p.set_bind_group(1, &bg1, &[]);
        p.set_bind_group(2, &bg2, &[]);
        p.set_bind_group(3, &bg3, &[]);
        p.set_vertex_buffer(0, vb.slice(..));
        p.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint16);
        p.draw_indexed(0..6, 0, 0..1);
    }
    enc.copy_texture_to_buffer(
        tgt.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &rb,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(256),
                rows_per_image: Some(9),
            },
        },
        wgpu::Extent3d {
            width: 9,
            height: 9,
            depth_or_array_layers: 1,
        },
    );
    gpu.queue.submit([enc.finish()]);
    let sl = rb.slice(..);
    sl.map_async(wgpu::MapMode::Read, |_| {});
    let _ = dev.poll(wgpu::PollType::wait_indefinitely());
    let data = sl.get_mapped_range().expect("mapped range");
    let i = 4 * 256 + 4 * 4;
    luma([data[i], data[i + 1], data[i + 2], data[i + 3]])
}

#[test]
fn two_channel_normal_and_mr_flags_work_for_static_and_skinned_shaders() {
    if Gpu::new_headless().is_err() {
        return;
    }
    let tilted = [0.0, -0.5, -0.866, 1.0];
    let head_on = [0.0, 0.0, -1.0, 1.0];
    for skinned in [false, true] {
        let up = render_2ch_sample(
            skinned,
            tilted,
            [128, 240, 0, 255],
            [220, 0, 0, 255],
            [1.0, 0.0, 1.0, 1.0],
        );
        let dn = render_2ch_sample(
            skinned,
            tilted,
            [128, 15, 0, 255],
            [220, 0, 0, 255],
            [1.0, 0.0, 1.0, 1.0],
        );
        assert!(
            up > dn + 60,
            "2-ch normal (skinned={skinned}) must reconstruct +Z and honor +Y vs -Y: up={up} dn={dn}"
        );
        let glossy = render_2ch_sample(
            skinned,
            head_on,
            [128, 128, 0, 255],
            [25, 255, 255, 255],
            [1.0, 0.0, 1.0, 1.0],
        );
        let matte = render_2ch_sample(
            skinned,
            head_on,
            [128, 128, 0, 255],
            [240, 255, 255, 255],
            [1.0, 0.0, 1.0, 1.0],
        );
        let dielectric = render_2ch_sample(
            skinned,
            head_on,
            [128, 128, 0, 255],
            [240, 0, 255, 255],
            [1.0, 0.0, 1.0, 1.0],
        );
        assert!(
            glossy > matte + 100,
            "2-ch MR (skinned={skinned}) must read rough from R: glossy={glossy} matte={matte}"
        );
        assert!(
            dielectric > matte + 100,
            "2-ch MR (skinned={skinned}) must read metal from G: dielectric={dielectric} metal={matte}"
        );
    }
}
