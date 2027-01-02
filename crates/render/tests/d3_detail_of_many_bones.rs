//! A part that several bones move is measured at their middle and at the size of the largest of them, and bones that it
//! does not have make no difference.

use assets3d::extract::ModelSimData;
use assets3d::*;
use fixed::{Aabb3, Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::DrawList;
use game::d3::{Camera3d, DrawItem3d, DrawList3d, Mesh3dId, ModelPack, Pose3d, Projection3d};
use render::capture::Capturer;
use render::d3::encode_qtangent_render;

/// The levels have 4, 2 and 1 triangles and start at these distances.
const STARTS: [i32; 3] = [0, 12, 26];
const EYE: f32 = 2.0;

/// A square whose middle is 1 to the right, moved by the bones `named` or by all.
fn mesh(named: &[u16]) -> Mesh3dId {
    let qtangent = encode_qtangent_render([0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0]);
    let corners = [(0.0f32, -1.0f32), (2.0, -1.0), (2.0, 1.0), (0.0, 1.0)];
    let vertex = |(x, y): (f32, f32)| L3dSkinnedVertex {
        pos: [x, y, 0.0].map(f32::to_bits),
        qtangent,
        color: [255; 4],
        uv0: [0; 2],
        joints: [0; 4],
        weights: [0xFFFF, 0, 0, 0],
    };
    let vertices = corners.map(vertex);
    let indices = [0u16, 1, 2, 0, 2, 3, 0, 1, 2, 0, 2, 3];
    let level = |(start, index_count): (i32, u32)| LodRange3d {
        index_offset: 0,
        index_count,
        max_screen_error_px: 0,
        min_distance_fx: Fx::from_int(start),
    };
    let input = L3d2CookedInput {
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
                name: "square".into(),
                part_order: None,
                group: 0,
                material: None,
                skin: None,
                bone_palette: named.to_vec(),
                vertex_format: VertexFormatId::Skinned44,
                vertex_offset: 0,
                vertex_count: 4,
                index_width: IndexWidth::U16,
                index_byte_offset: 0,
                lods: STARTS.into_iter().zip([12, 6, 3]).map(level).collect(),
                morph_names: vec![],
                default_morph_weights: vec![],
            }],
            materials: vec![],
            textures: vec![],
        },
        vertex_bytes: bytemuck::cast_slice(&vertices).to_vec(),
        index_bytes: indices.iter().flat_map(|i| i.to_le_bytes()).collect(),
        morphs: vec![],
        tex_bytes: vec![],
        debug_edges: None,
        geometry_codec: ChunkCodec::Raw,
        tex_codec: ChunkCodec::Raw,
    };
    let blob: &'static [u8] = Vec::leak(encode_l3d2(&input).unwrap());
    let blobs = Vec::leak(vec![blob]);
    let pack = Box::leak(Box::new(ModelPack { blobs }));
    Mesh3dId { pack, index: 0 }
}

/// How far back a bone is, and its size in quarters.
type Bone = (i32, i32);

/// What the rule gives: triangles for the distance of the middle of the bones over the size of the largest.
fn expected(bones: &[Bone], flat: Option<f32>) -> u64 {
    let mean = |f: fn(&Bone) -> f32| bones.iter().map(f).sum::<f32>() / bones.len() as f32;
    let (back, right) = (mean(|b| b.0 as f32), mean(|b| b.1 as f32 / 4.0));
    let largest = bones.iter().map(|b| b.1).max().unwrap() as f32 / 4.0;
    // Half of 256 pixels at 90 degrees, where a distance counts for 720.
    let pixels = 720.0 / 128.0;
    let away = flat.unwrap_or((EYE + back).hypot(right));
    let level = STARTS
        .iter()
        .filter(|s| away * pixels / largest >= **s as f32);
    [4, 2, 1][level.count() - 1]
}

fn triangles(cap: &mut Capturer, mesh: Mesh3dId, bones: &[Bone], flat: Option<i32>) -> u64 {
    let mut list = DrawList3d::default();
    let at = |z: f32| WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx((z * 65536.0) as i32));
    let (near, far) = (Fx::ratio(1, 10), Fx::from_int(200));
    let projection = match flat {
        Some(half) => Projection3d::Orthographic {
            half_height: Fx::from_int(half),
            near,
            far,
        },
        None => Projection3d::Perspective {
            fov_y: Angle::from_degrees(90),
            near,
            far,
        },
    };
    list.set_camera(Camera3d::look_at(at(EYE), at(0.0), Vec3Fx::Y, projection));
    let matrix = |&(back, quarters): &Bone| {
        let size = Vec3Fx::new(Fx::ratio(quarters, 4), Fx::ratio(1, 8), Fx::ratio(1, 8));
        Affine3::from_trs(-Vec3Fx::Z * Fx::from_int(back), QuatFx::IDENTITY, size)
    };
    let bones: Vec<_> = bones.iter().map(matrix).collect();
    let item = DrawItem3d::SkinnedMesh {
        pose: Pose3d::default(),
        scale: Vec3Fx::ONE,
        mesh,
        group_mask: u64::MAX,
        skin_pose: list.push_skin_pose(&bones),
        morph_weights: list.push_morph_weights(&[]),
        material_override: None,
        cast_shadows: false,
    };
    list.push(2, item);
    // What is out of view counts too, wherever the bones are.
    cap.composer().d3_mut().draw_unseen(true);
    cap.capture_3d(&list, &DrawList::default(), [256, 256])
        .unwrap();
    cap.composer().d3().view_stats().triangles
}

#[test]
fn the_middle_and_the_largest_of_its_bones_choose_the_level() {
    let mut cap = Capturer::new().unwrap();
    let (named, all) = (mesh(&[1, 3]), mesh(&[]));
    let mut levels = [0; 5];
    for near in [0, 2, 5] {
        for far in [0, 6, 20] {
            for size in [2, 4, 7, 16] {
                let bones = [(90, 1), (near, size), (0, 40), (far, 3)];
                let mine = [bones[1], bones[3]];
                for flat in [None, Some(1), Some(4), Some(15)] {
                    // An orthographic camera shows things as large as a distance of half its height does at 90 degrees.
                    let away = flat.map(|half| half as f32);
                    let case = (bones, flat);
                    let found = triangles(&mut cap, named, &bones, flat);
                    assert_eq!(found, expected(&mine, away), "two of {case:?}");
                    levels[found as usize] += 1;
                    let found = triangles(&mut cap, all, &bones, flat);
                    assert_eq!(found, expected(&bones, away), "all of {case:?}");
                }
            }
        }
    }
    assert!([1, 2, 4].into_iter().all(|t| levels[t] > 9), "{levels:?}");
}
