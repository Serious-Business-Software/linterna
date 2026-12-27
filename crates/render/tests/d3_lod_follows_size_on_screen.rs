//! The level of detail follows how large a part is on screen: its instance's scale, where the part itself is, the pose
//! that moves it, and an orthographic camera's zoom.

use assets3d::extract::ModelSimData;
use assets3d::*;
use fixed::{Aabb3, Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{Camera3d, DrawItem3d, DrawList3d, Mesh3dId, ModelPack, Pose3d, Projection3d};
use render::capture::Capturer;
use render::d3::encode_qtangent_render;

/// Three quads, 3, 1.6 and 0.6 wide, as the three levels of one part whose middle is `up` units above the origin.
fn blob(skinned: bool, up: f32, size: f32) -> Vec<u8> {
    let qt = encode_qtangent_render([0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0]);
    let (mut vertex_bytes, mut index_bytes, mut lods) = (Vec::new(), Vec::new(), Vec::new());
    for (i, hw) in [1.5f32, 0.8, 0.3].into_iter().enumerate() {
        for (x, y) in [(-hw, -0.8f32), (hw, -0.8), (hw, 0.8), (-hw, 0.8)] {
            let pos = [x * size, up + y * size, 0.0].map(f32::to_bits);
            if skinned {
                vertex_bytes.extend_from_slice(bytemuck::bytes_of(&L3dSkinnedVertex {
                    pos,
                    qtangent: qt,
                    color: [255; 4],
                    uv0: [0; 2],
                    joints: [0; 4],
                    weights: [0xFFFF, 0, 0, 0],
                }));
            } else {
                vertex_bytes.extend_from_slice(bytemuck::bytes_of(&L3dStaticVertex {
                    pos,
                    qtangent: qt,
                    color: [255; 4],
                    uv0: [0; 2],
                }));
            }
        }
        let b = i as u16 * 4;
        for k in [b, b + 1, b + 2, b, b + 2, b + 3] {
            index_bytes.extend_from_slice(&k.to_le_bytes());
        }
        lods.push(LodRange3d {
            index_offset: i as u32 * 6,
            index_count: 6,
            max_screen_error_px: i as u16,
            min_distance_fx: Fx(([0.0, 12.0, 26.0][i] * size * 65536.0) as i32),
        });
    }
    encode_l3d2(&L3d2CookedInput {
        profile: L3d2Profile::Portable,
        render_fingerprint: [1; 32],
        sim: L3dSimBundle {
            sim_fingerprint: [7; 32],
            sim: ModelSimData {
                authored_forward: AuthoredForward::NegZ,
                bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::ONE),
                sockets: vec![],
                equipment_sets: vec![],
                submesh_groups: vec![0],
                colliders: vec![],
            },
            skins: vec![],
            clips: vec![],
            morph_count: 0,
            default_morph_weights: vec![],
        },
        meta: L3d2Meta {
            submeshes: vec![L3d2SubmeshMeta {
                name: "quad".into(),
                part_order: None,
                group: 0,
                material: None,
                skin: None,
                bone_palette: if skinned { vec![0] } else { vec![] },
                vertex_format: if skinned {
                    VertexFormatId::Skinned44
                } else {
                    VertexFormatId::Static32
                },
                vertex_offset: 0,
                vertex_count: 12,
                index_width: IndexWidth::U16,
                index_byte_offset: 0,
                lods,
                morph_names: vec![],
                default_morph_weights: vec![],
            }],
            materials: vec![],
            textures: vec![],
        },
        vertex_bytes,
        index_bytes,
        morphs: vec![],
        tex_bytes: vec![],
        debug_edges: None,
        geometry_codec: ChunkCodec::Raw,
        tex_codec: ChunkCodec::Raw,
    })
    .unwrap()
}

fn fx(v: f32) -> Fx {
    Fx((v * 65536.0) as i32)
}

struct Shot {
    skinned: bool,
    up: f32,
    size: f32,
    scale: f32,
    bone: Affine3,
    eye: [f32; 2],
    projection: Projection3d,
}

/// The width of the part on the middle row over its height on the middle column: about 1.9 at full detail, 1 at the
/// second level and 0.4 at the third.
fn shape(cap: &mut Capturer, s: &Shot) -> f32 {
    let bytes: &'static [u8] = Box::leak(blob(s.skinned, s.up, s.size).into_boxed_slice());
    let blobs: &'static [&'static [u8]] = Box::leak(vec![bytes].into_boxed_slice());
    let mesh = Mesh3dId {
        pack: Box::leak(Box::new(ModelPack { blobs })),
        index: 0,
    };
    let mut list = DrawList3d::default();
    let at = |z| WorldPos3::from_units(Fx::ZERO, fx(s.eye[0]), fx(z));
    list.set_camera(Camera3d::look_at(
        at(s.eye[1]),
        at(0.0),
        Vec3Fx::Y,
        s.projection,
    ));
    let (pose, scale) = (Pose3d::default(), Vec3Fx::splat(fx(s.scale)));
    if s.skinned {
        let skin_pose = list.push_skin_pose(&[s.bone]);
        let morph_weights = list.push_morph_weights(&[]);
        list.push(
            2,
            DrawItem3d::SkinnedMesh {
                pose,
                scale,
                mesh,
                group_mask: u64::MAX,
                skin_pose,
                morph_weights,
                material_override: None,
                cast_shadows: false,
            },
        );
    } else {
        list.push(
            2,
            DrawItem3d::Mesh {
                pose,
                scale,
                mesh,
                submesh: None,
                material_override: None,
                cast_shadows: false,
            },
        );
    }
    let ids = cap.capture_ids_3d(&list, [256, 256]).unwrap();
    let row = (0..256)
        .filter(|x| ids.ids[128 * 256 + x] == Some(2))
        .count();
    let col = (0..256)
        .filter(|y| ids.ids[y * 256 + 128] == Some(2))
        .count();
    assert!(col > 4, "the part is in view");
    row as f32 / col as f32
}

fn perspective() -> Projection3d {
    Projection3d::Perspective {
        fov_y: Angle::from_degrees(90),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(400),
    }
}

fn orthographic(half_height: i32) -> Projection3d {
    Projection3d::Orthographic {
        half_height: Fx::from_int(half_height),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(400),
    }
}

fn base(skinned: bool) -> Shot {
    Shot {
        skinned,
        up: 0.0,
        size: 1.0,
        scale: 1.0,
        bone: Affine3::IDENTITY,
        eye: [0.0, 2.0],
        projection: perspective(),
    }
}

#[test]
fn a_scaled_up_model_keeps_its_detail_up_close() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    for skinned in [false, true] {
        let mut s = base(skinned);
        assert!(shape(&mut cap, &s) > 1.6, "full detail at 2 units");
        (s.scale, s.eye) = (10.0, [0.0, 20.0]);
        let big = shape(&mut cap, &s);
        assert!(big > 1.6, "ten times larger, ten times further: {big}");
        (s.scale, s.eye) = (0.5, [0.0, 3.0]);
        let small = shape(&mut cap, &s);
        assert!(small < 0.6, "half the size, as if at 6 units: {small}");
    }
}

#[test]
fn a_part_far_from_the_model_origin_is_measured_where_it_is() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    for skinned in [false, true] {
        let mut s = base(skinned);
        (s.up, s.eye) = (40.0, [40.0, 2.0]);
        let near = shape(&mut cap, &s);
        assert!(near > 1.6, "the camera is 2 units from the part: {near}");
    }
}

#[test]
fn a_posed_part_is_measured_where_its_bones_put_it() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    // Bound in centimetres 40 units up, and drawn by its bone at a hundredth of that at the origin.
    let mut s = base(true);
    (s.up, s.size) = (40.0, 100.0);
    s.bone = Affine3::from_trs(
        Vec3Fx::new(Fx::ZERO, Fx::ratio(-4, 10), Fx::ZERO),
        QuatFx::IDENTITY,
        Vec3Fx::splat(Fx::ratio(1, 100)),
    );
    let near = shape(&mut cap, &s);
    assert!(near > 1.6, "2 units away: {near}");
    s.eye[1] = 12.0;
    let far = shape(&mut cap, &s);
    assert!(far < 0.6, "12 units away: {far}");
}

#[test]
fn an_orthographic_camera_picks_detail_by_zoom_and_not_distance() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    for skinned in [false, true] {
        let mut s = base(skinned);
        (s.eye, s.projection) = ([0.0, 60.0], orthographic(2));
        let near = shape(&mut cap, &s);
        assert!(near > 1.6, "zoomed in from 60 units away: {near}");
        (s.eye, s.projection) = ([0.0, 2.0], orthographic(20));
        let far = shape(&mut cap, &s);
        assert!(far < 0.6, "zoomed out from 2 units away: {far}");
    }
}
