#![cfg(feature = "d3")]

use assets3d::extract::{ColliderTag3d, ModelSimData};
use assets3d::forward::AuthoredForward;
use assets3d::material::{MaterialAsset3d, UvTransform3d};
use assets3d::model::ModelAsset3d;
use assets3d::morph::MorphTargetAsset3d;
use assets3d::verts::{L3dVertexWords, SubmeshAsset3d};
use fixed::{Aabb3, Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    AlphaMode3d, Camera3d, DrawItem3d, DrawList3d, Environment3d, Mesh3dId, ModelPack, Pose3d,
    Projection3d, Sky3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::Renderer3d;
use std::sync::LazyLock;

fn quad_submesh(
    [x0, x1, y0, y1]: [f32; 4],
    group: u8,
    mat: u16,
    joint: u8,
    with_morph: bool,
) -> SubmeshAsset3d {
    let n = [0.0f32.to_bits(), 0.0f32.to_bits(), 1.0f32.to_bits()];
    let t = [
        1.0f32.to_bits(),
        0.0f32.to_bits(),
        0.0f32.to_bits(),
        1.0f32.to_bits(),
    ];
    let j = u32::from(joint);
    let mk_v = |x: f32, y: f32| L3dVertexWords {
        pos: [x.to_bits(), y.to_bits(), 0.0f32.to_bits()],
        normal: n,
        uv0: [0; 2],
        tangent: t,
        color_rgba8: 0xFFFF_FFFF,
        uv1: [0; 2],
        joints_u8x4: j,
        weights_unorm16x4: [65535, 0],
    };
    let morph_targets = if with_morph {
        vec![MorphTargetAsset3d {
            name: "lift".into(),
            pos_deltas: vec![[0.0f32.to_bits(), 1.4f32.to_bits(), 0.0f32.to_bits()]; 4],
            normal_deltas: vec![[0; 3]; 4],
            tangent_deltas: vec![[0; 3]; 4],
        }]
    } else {
        Vec::new()
    };
    SubmeshAsset3d {
        name: format!("sub_{group}"),
        part_order: Some(u32::from(group)),
        group,
        material: Some(mat),
        skin: None,
        bone_palette: vec![0, 1],
        vertices: vec![mk_v(x0, y0), mk_v(x1, y0), mk_v(x1, y1), mk_v(x0, y1)],
        indices: vec![0, 1, 2, 0, 2, 3],
        morph_targets,
        default_morph_weights: if with_morph { vec![Fx::ZERO] } else { vec![] },
    }
}

fn mat_asset(r: u8, g: u8, b: u8) -> MaterialAsset3d {
    MaterialAsset3d {
        base_color: Rgba::new(r, g, b, 255),
        metallic: 0,
        roughness: 200,
        emissive: Rgba::new(r, g, b, 255),
        emissive_strength: Fx::ONE,
        alpha_mode: AlphaMode3d::Opaque,
        double_sided: true,
        unlit: true,
        uv_transform: UvTransform3d::default(),
        base_color_tex: None,
        normal_tex: None,
        metallic_roughness_tex: None,
        occlusion_tex: None,
        emissive_tex: None,
    }
}

static PACK: LazyLock<ModelPack> = LazyLock::new(|| {
    let model = ModelAsset3d {
        fingerprint: [7; 32],
        sim: ModelSimData {
            authored_forward: AuthoredForward::NegZ,
            bounds: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::splat(Fx::from_int(2))),
            sockets: vec![],
            equipment_sets: vec![],
            submesh_groups: vec![0, 1],
            colliders: vec![assets3d::extract::ExtractedCollider3d {
                name: "hull".into(),
                kind: ColliderTag3d::Convex,
                aabb: Aabb3::from_center_half_extents(Vec3Fx::ZERO, Vec3Fx::ONE),
                hull_points: vec![],
            }],
        },
        submeshes: vec![
            quad_submesh([-0.8, 0.0, -0.5, 0.3], 0, 0, 1, true),
            quad_submesh([0.2, 0.9, -0.5, 0.3], 1, 1, 0, false),
        ],
        materials: vec![mat_asset(40, 220, 80), mat_asset(230, 60, 40)],
        textures: vec![],
        skins: vec![],
        clips: vec![],
    };
    let encoded: &'static [u8] = Box::leak(model.encode_l3d().into_boxed_slice());
    let blobs: &'static [&'static [u8]] = Box::leak(Box::new([encoded]));
    ModelPack { blobs }
});

fn make_list(bone1: Affine3, morphs: &[(u16, Fx)], group_mask: u64) -> DrawList3d {
    let mut list = DrawList3d::new();
    list.set_camera(Camera3d::look_at(
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(4)),
        WorldPos3::ORIGIN,
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(30),
        },
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Black),
        ..Default::default()
    });
    let skin_pose = list.push_skin_pose(&[Affine3::IDENTITY, bone1]);
    let morph_weights = list.push_morph_weights(morphs);
    list.push_snapped(
        77,
        DrawItem3d::SkinnedMesh {
            pose: Pose3d {
                pos: WorldPos3::ORIGIN,
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::ONE,
            mesh: Mesh3dId {
                pack: &PACK,
                index: 0,
            },
            group_mask,
            skin_pose,
            morph_weights,
            material_override: None,
            cast_shadows: true,
        },
    );
    list
}

fn green_centroid_y(rgba: &[u8], w: usize, h: usize) -> f32 {
    let (mut sum_y, mut cnt) = (0.0f32, 0.0f32);
    for y in 0..h {
        for x in 0..w {
            let p = (y * w + x) * 4;
            if rgba[p + 1] > 100 && rgba[p] < 100 {
                sum_y += y as f32;
                cnt += 1.0;
            }
        }
    }
    sum_y / cnt.max(1.0)
}

#[test]
fn skinned_mesh_renders_bones_morphs_and_equipment_mask() {
    let _ = Renderer3d::has_skin_pipelines;
    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    let empty = DrawList::default();
    let rest_l = make_list(Affine3::IDENTITY, &[], u64::MAX);
    let rest_img = cap
        .capture_3d(&rest_l, &empty, [64, 64])
        .expect("rest")
        .pixels;
    let ids = cap.capture_ids_3d(&rest_l, [64, 64]).expect("ids").ids;
    assert!(
        ids.contains(&Some(77)),
        "ObjectId should include skinned item 77"
    );

    let shifted_bone = Affine3::from_trs(
        Vec3Fx::new(Fx::ZERO, Fx::from_int(1), Fx::ZERO),
        QuatFx::IDENTITY,
        Vec3Fx::ONE,
    );
    let bone_img = cap
        .capture_3d(&make_list(shifted_bone, &[], u64::MAX), &empty, [64, 64])
        .expect("bone")
        .pixels;
    let y_rest = green_centroid_y(&rest_img, 64, 64);
    let y_bone = green_centroid_y(&bone_img, 64, 64);
    assert!(
        y_bone < y_rest - 5.0,
        "bone +Y shift moves green quad up: {y_bone} vs {y_rest}"
    );

    let morph_img = cap
        .capture_3d(
            &make_list(Affine3::IDENTITY, &[(0, Fx::ONE)], u64::MAX),
            &empty,
            [64, 64],
        )
        .expect("morph")
        .pixels;
    let y_morph = green_centroid_y(&morph_img, 64, 64);
    assert!(
        y_morph < y_rest - 5.0,
        "morph +Y delta moves green quad up: {y_morph} vs {y_rest}"
    );

    let masked_img = cap
        .capture_3d(&make_list(Affine3::IDENTITY, &[], 1u64), &empty, [64, 64])
        .expect("masked")
        .pixels;
    let red_full = rest_img
        .chunks_exact(4)
        .filter(|p| p[0] > 100 && p[1] < 100)
        .count();
    let red_masked = masked_img
        .chunks_exact(4)
        .filter(|p| p[0] > 100 && p[1] < 100)
        .count();
    assert!(
        red_full > 20 && red_masked == 0,
        "red full={red_full}, masked={red_masked}"
    );
}
