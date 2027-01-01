//! Maps of lamps that differ in one thing alone, which a renderer that keeps maps must notice. Each picture is compared with
//! one of a renderer that draws every map every time.

mod support {
    pub mod every_kind;
    pub mod lamp_casters;
    pub mod lamps;
}

use assets3d::extract::ModelSimData;
use assets3d::*;
use fixed::{Aabb3, Fx, Vec3Fx};
use game::d3::{DrawItem3d, DrawList3d, Mesh3dId, ModelPack, Primitive3d};
use render::capture::Capturer;
use render::d3::encode_qtangent_render;
use support::every_kind::Things;
use support::lamp_casters::push_flat;
use support::lamps::{block, camera, draw, grey, point, pose, scene, shadowed, way};

/// Draws the frames in order, and says how many bytes of the second picture are not as in the first.
fn same_as_anew(name: &str, frames: &[DrawList3d]) -> usize {
    let (mut keeps, mut anew) = (Capturer::new().unwrap(), Capturer::new().unwrap());
    keeps.composer().d3_mut().keep_lamp_maps(true);
    let pictures = frames.iter().enumerate().map(|(i, list)| {
        let (found, wanted) = (draw(&mut keeps, list).pixels, draw(&mut anew, list).pixels);
        assert!(found == wanted, "{name}: frame {i} looks different");
        wanted
    });
    let pictures: Vec<_> = pictures.collect();
    let both = pictures[0].iter().zip(&pictures[1]);
    both.filter(|(a, b)| a != b).count()
}

fn quiet(mut item: DrawItem3d) -> DrawItem3d {
    if let DrawItem3d::Primitive { cast_shadows, .. } = &mut item {
        *cast_shadows = false;
    }
    item
}

#[test]
fn whether_both_sides_cast_is_noticed() {
    let things = Things::new();
    // A plane and a packed model, with their only side away from the lamp.
    for which in [0, 1] {
        let frames = [true, false, true].map(|both_sides| {
            let items = [block([0, -1, 0], [200, 2, 200]), point([0, 30, 0], 120)];
            let list = scene(camera([40, 60, 80], [0, 0, 0]), &items);
            let mut list = shadowed(&list, 8);
            push_flat(
                &mut list,
                &things,
                (which, 90),
                ([0, 10, 0], false),
                both_sides,
            );
            list
        });
        assert!(same_as_anew("sides", &frames) > 300, "{which}");
    }
}

#[test]
fn another_level_of_detail_is_noticed() {
    let blob = &*Vec::leak(quads());
    let pack = Box::leak(Box::new(ModelPack {
        blobs: Vec::leak(vec![blob]),
    }));
    let mut material = grey();
    material.double_sided = true;
    let model = DrawItem3d::Mesh {
        pose: pose([0, 12, 0]),
        scale: Vec3Fx::ONE,
        mesh: Mesh3dId { pack, index: 0 },
        submesh: None,
        material_override: Some(material),
        cast_shadows: true,
    };
    let floor = block([0, -1, 0], [200, 2, 200]);
    let items = [floor, model, point([0, 30, 30], 120)];
    let seen = |far: i32| shadowed(&scene(camera([0, far / 2, far], [0, 0, 0]), &items), 8);
    same_as_anew("levels", &[12, 25, 60, 62, 12].map(seen));
}

#[test]
fn a_map_is_emptied_when_nothing_looks_at_it() {
    let lamp = point([0, 30, 0], 120);
    let ceiling = quiet(block([0, 60, 0], [200, 2, 200]));
    let ball = DrawItem3d::Primitive {
        pose: pose([0, 45, 0]),
        scale: way([10, 10, 10]),
        shape: Primitive3d::Sphere,
        material: grey(),
        cast_shadows: true,
    };
    let frame = |(up, there): (bool, bool)| {
        let mut items = vec![
            block([0, -1, 0], [200, 2, 200]),
            ceiling.clone(),
            lamp.clone(),
        ];
        items.extend(there.then(|| ball.clone()));
        let eye = match up {
            true => camera([60, 30, 60], [0, 60, 0]),
            false => camera([5, 20, 5], [0, 0, 0]),
        };
        shadowed(&scene(eye, &items), 8)
    };
    // The ball above the lamp goes while the camera looks down, and the map that had it is then needed without it.
    same_as_anew(
        "left out",
        &[(true, true), (false, true), (false, false), (true, false)].map(frame),
    );
    assert!(
        same_as_anew(
            "with and without",
            &[(true, true), (true, false)].map(frame)
        ) > 100
    );
}

/// Three quads, 3, 1.6 and 0.6 wide, as the three levels of one part.
fn quads() -> Vec<u8> {
    let qt = encode_qtangent_render([0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0]);
    let (mut vertex_bytes, mut index_bytes, mut lods) = (Vec::new(), Vec::new(), Vec::new());
    for (i, hw) in [1.5f32, 0.8, 0.3].into_iter().enumerate() {
        for (x, y) in [(-hw, -0.8f32), (hw, -0.8), (hw, 0.8), (-hw, 0.8)] {
            let pos = [x, y, 0.0].map(f32::to_bits);
            vertex_bytes.extend_from_slice(bytemuck::bytes_of(&L3dStaticVertex {
                pos,
                qtangent: qt,
                color: [255; 4],
                uv0: [0; 2],
            }));
        }
        let b = i as u16 * 4;
        for k in [b, b + 1, b + 2, b, b + 2, b + 3] {
            index_bytes.extend_from_slice(&k.to_le_bytes());
        }
        lods.push(LodRange3d {
            index_offset: i as u32 * 6,
            index_count: 6,
            max_screen_error_px: i as u16,
            min_distance_fx: Fx(([0.0, 12.0, 26.0][i] * 65536.0) as i32),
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
                bone_palette: vec![],
                vertex_format: VertexFormatId::Static32,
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
