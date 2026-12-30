//! A packed model on a skeleton of more than 64 bones is drawn just where its bones put it.

use assets3d::{L3dSimBundle, ModelAsset3d};
use devtools::models3d::prepare_model_for_pack;
use devtools::models3d_cook::{ModelPackOptions, cook_model_to_l3d2};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Mesh3dId, ModelPack, Pose3d, Projection3d,
    Sky3d,
};
use game::{Color, DrawList};
use render::capture::Capturer;
use render::gpu::Gpu;
use serde_json::{Value, json};
use skel3d::{Skeleton3d, SkeletonData3d};

const SIZE: [u32; 2] = [320, 240];
const ACROSS: usize = 20;

fn push(bin: &mut Vec<u8>, views: &mut Vec<Value>, bytes: Vec<u8>) {
    views.push(json!({ "buffer": 0, "byteOffset": bin.len(), "byteLength": bytes.len() }));
    bin.extend(bytes);
    bin.resize(bin.len().next_multiple_of(4), 0);
}

fn floats(v: impl IntoIterator<Item = f32>) -> Vec<u8> {
    v.into_iter().flat_map(f32::to_le_bytes).collect()
}

/// Rows of ten bones, each after the one before, and each row on the start of the one below it.
fn parent(bone: usize) -> Option<usize> {
    match bone % 10 {
        0 => bone.checked_sub(10),
        _ => Some(bone - 1),
    }
}

/// How far a bone is from the one before.
const STEP: [f32; 3] = [0.03125, 0.015625, 0.0];

fn depth(bone: usize) -> usize {
    parent(bone).map_or(1, |p| depth(p) + 1)
}

/// The bones that move a corner of a square, and how much.
fn pull(corner: usize, bones: usize) -> [(usize, f32); 2] {
    let square = corner / 4;
    [(square, 0.75), ((square + 7) % bones, 0.25)]
}

/// The corners of a square for each bone, in a grid.
fn rest(bones: usize) -> Vec<[f32; 3]> {
    let place = |i: usize| {
        let (square, corner) = (i / 4, i % 4);
        let (x, y) = ((square % ACROSS) as f32, (square / ACROSS) as f32);
        let (right, up) = ([0.0, 0.8, 0.8, 0.0][corner], [0.0, 0.0, 0.8, 0.8][corner]);
        [(x + right) * 0.15 - 1.5, (y + up) * 0.15 - 1.0, 0.0]
    };
    (0..4 * bones).map(place).collect()
}

/// A model of squares, each in its own color and on its own bone.
fn glb(places: &[[f32; 3]], skinned: bool) -> Vec<u8> {
    let (corners, bones) = (places.len(), places.len() / 4);
    let (mut bin, mut views) = (Vec::new(), Vec::new());
    push(
        &mut bin,
        &mut views,
        floats(places.iter().flatten().copied()),
    );
    let ahead = [0.0, 0.0, 1.0].repeat(corners);
    push(&mut bin, &mut views, floats(ahead));
    let color = |i: usize| {
        let square = i / 4;
        let part = |k: usize| (60 + (square * k) % 5 * 45) as u8;
        [part(1), part(2), part(3), 255]
    };
    push(&mut bin, &mut views, (0..corners).flat_map(color).collect());
    let square = |s: usize| [0, 1, 2, 0, 2, 3].map(|c| (4 * s + c) as u16);
    let indices = (0..bones).flat_map(square).flat_map(u16::to_le_bytes);
    push(&mut bin, &mut views, indices.collect());
    let joints = |i: usize| {
        let [a, b] = pull(i, bones);
        [a.0 as u16, b.0 as u16, 0, 0]
    };
    let joints = (0..corners).flat_map(joints).flat_map(u16::to_le_bytes);
    push(&mut bin, &mut views, joints.collect());
    let weights = |i: usize| {
        let [a, b] = pull(i, bones);
        [a.1, b.1, 0.0, 0.0]
    };
    push(&mut bin, &mut views, floats((0..corners).flat_map(weights)));
    let back = |bone: usize| {
        let mut m = [0.0f32; 16];
        [0, 5, 10, 15].into_iter().for_each(|k| m[k] = 1.0);
        (0..3).for_each(|k| m[12 + k] = -STEP[k] * depth(bone) as f32);
        m
    };
    push(&mut bin, &mut views, floats((0..bones).flat_map(back)));

    let mut part = json!({
        "attributes": { "POSITION": 0, "NORMAL": 1, "COLOR_0": 2 }, "indices": 3, "material": 0
    });
    let mut nodes = vec![json!({ "name": "body", "mesh": 0 })];
    let mut root = json!({
        "asset": { "version": "2.0", "extras": { "renderForward": "-Z" } },
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": views,
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": corners, "type": "VEC3",
              "min": [-9, -9, -9], "max": [9, 9, 9] },
            { "bufferView": 1, "componentType": 5126, "count": corners, "type": "VEC3" },
            { "bufferView": 2, "componentType": 5121, "normalized": true, "count": corners, "type": "VEC4" },
            { "bufferView": 3, "componentType": 5123, "count": 6 * bones, "type": "SCALAR" },
            { "bufferView": 4, "componentType": 5123, "count": corners, "type": "VEC4" },
            { "bufferView": 5, "componentType": 5126, "count": corners, "type": "VEC4" },
            { "bufferView": 6, "componentType": 5126, "count": bones, "type": "MAT4" },
        ],
        "extensionsUsed": ["KHR_materials_unlit"],
        "materials": [{ "doubleSided": true, "extensions": { "KHR_materials_unlit": {} } }],
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
    });
    if skinned {
        part["attributes"]["JOINTS_0"] = json!(4);
        part["attributes"]["WEIGHTS_0"] = json!(5);
        nodes[0]["skin"] = json!(0);
        for bone in 0..bones {
            let next = (0..bones).filter(|b| parent(*b) == Some(bone));
            let next: Vec<usize> = next.map(|b| b + 1).collect();
            nodes
                .push(json!({ "name": format!("b{bone}"), "translation": STEP, "children": next }));
        }
        let joints: Vec<usize> = (1..=bones).collect();
        root["skins"] = json!([{ "joints": joints, "inverseBindMatrices": 6 }]);
        root["scenes"] = json!([{ "nodes": [0, 1] }]);
    }
    root["meshes"] = json!([{ "primitives": [part] }]);
    root["nodes"] = json!(nodes);
    let mut text = serde_json::to_vec(&root).unwrap();
    text.resize(text.len().next_multiple_of(4), b' ');
    let total = 28 + text.len() + bin.len();
    let head = [0x4654_6C67, 2, total as u32, text.len() as u32, 0x4E4F_534A];
    let mut out: Vec<u8> = head.into_iter().flat_map(u32::to_le_bytes).collect();
    out.extend(text);
    let head = [bin.len() as u32, 0x004E_4942];
    out.extend(head.into_iter().flat_map(u32::to_le_bytes));
    out.extend(bin);
    out
}

/// Packs a model the way a game does.
fn packed(glb: &[u8]) -> (Mesh3dId, &'static [u8]) {
    let (mut model, _) = ModelAsset3d::from_glb_bytes(glb).unwrap();
    prepare_model_for_pack(&mut model).unwrap();
    assert!(model.submeshes.iter().all(|s| s.bone_palette.len() <= 64));
    let blob = cook_model_to_l3d2(&model, &ModelPackOptions::default()).unwrap();
    let blob: &'static [u8] = Vec::leak(blob);
    let pack = Box::leak(Box::new(ModelPack {
        blobs: Vec::leak(vec![blob]),
    }));
    (Mesh3dId { pack, index: 0 }, blob)
}

fn scene() -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(30),
    };
    let eye = WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(4));
    let camera = Camera3d::look_at(eye, WorldPos3::ORIGIN, Vec3Fx::Y, projection);
    list.set_camera(camera);
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Black),
        ..Environment3d::default()
    });
    list
}

const HERE: Pose3d = Pose3d {
    pos: WorldPos3::ORIGIN,
    rot: QuatFx::IDENTITY,
};

/// Where the bones put the corners, worked out here.
fn moved(places: &[[f32; 3]], bones: &[Affine3]) -> Vec<[f32; 3]> {
    let one = f64::from(Fx::ONE.0);
    let corner = |(i, p): (usize, &[f32; 3])| {
        let [x, y, z] = p.map(|v| Fx((f64::from(v) * one).round() as i32));
        let mut at = [0.0f64; 3];
        for (bone, weight) in pull(i, bones.len()) {
            let to = bones[bone].apply(Vec3Fx::new(x, y, z));
            for (sum, v) in at.iter_mut().zip([to.x, to.y, to.z]) {
                *sum += f64::from(v.0) / one * f64::from(weight);
            }
        }
        at.map(|v| v as f32)
    };
    places.iter().enumerate().map(corner).collect()
}

fn check(cap: &mut Capturer, bones: usize) {
    let places = rest(bones);
    let (mesh, blob) = packed(&glb(&places, true));
    let rig = SkeletonData3d::from_sim(&L3dSimBundle::decode(blob).unwrap()).unwrap();
    assert_eq!(rig.bones().len(), bones);

    let mut pose = rig.setup_pose_eval();
    for (i, bone) in pose.local.iter_mut().enumerate() {
        let turn = Angle::from_degrees(4 * (i as i32 % 3 - 1));
        bone.rot = QuatFx::from_axis_angle(Vec3Fx::Z, turn);
        bone.pos.x = bone.pos.x.add_sat(Fx::ratio(i as i32 % 5 - 2, 100));
    }
    let mut body = Skeleton3d::new();
    let mut picture = |body: &Skeleton3d| {
        let mut list = scene();
        body.draw(1, HERE, Vec3Fx::ONE, mesh, &rig, &mut list);
        let shot = cap.capture_3d(&list, &DrawList::default(), SIZE);
        shot.unwrap().pixels
    };
    let still = picture(&body);
    body.set_pose_override(Some(pose));
    let posed = picture(&body);

    // The packer may put the bones in another order, so they are taken by name.
    let all = body.skin_matrices(&rig);
    let by_name = |i: usize| all[usize::from(rig.bone_id(&format!("b{i}")).unwrap().0)];
    let by_name: Vec<Affine3> = (0..bones).map(by_name).collect();
    let mut plain = |places: &[[f32; 3]]| {
        let mut list = scene();
        let item = DrawItem3d::Mesh {
            pose: HERE,
            scale: Vec3Fx::ONE,
            mesh: packed(&glb(places, false)).0,
            submesh: None,
            material_override: None,
            cast_shadows: true,
        };
        list.push(1, item);
        let shot = cap.capture_3d(&list, &DrawList::default(), SIZE);
        shot.unwrap().pixels
    };
    let differ = |a: &[u8], b: &[u8]| {
        let pairs = a.chunks_exact(4).zip(b.chunks_exact(4));
        pairs.filter(|(a, b)| a != b).count()
    };
    // The first pixel is the sky.
    let sky = &still[..4];
    let drawn = still.chunks_exact(4).filter(|p| *p != sky).count();
    assert!(drawn > 40 * bones, "{bones} bones: {drawn} pixels");
    // A corner can fall on the other side of the middle of a pixel, but a square in another place is over 40 pixels.
    let few = drawn / 500;
    let off = differ(&still, &plain(&places));
    assert!(off <= few, "{bones} bones at rest: {off} of {drawn}");
    let off = differ(&posed, &plain(&moved(&places, &by_name)));
    assert!(off <= few, "{bones} bones posed: {off} of {drawn}");
    let change = differ(&still, &posed);
    assert!(change > drawn / 4, "{bones} bones: {change} of {drawn}");
}

#[test]
fn a_model_on_65_or_200_bones_is_drawn_where_they_put_it() {
    let mut cap = Capturer::new().unwrap();
    check(&mut cap, 65);
    check(&mut cap, 200);
}

#[test]
fn a_model_on_300_bones_is_drawn_where_they_put_it() {
    check(&mut Capturer::new().unwrap(), 300);
}

/// OpenGL ES 3.0 is the nearest thing to WebGL2 outside a browser. Skipped where there is none.
#[test]
fn a_model_on_300_bones_is_drawn_where_they_put_it_with_opengl_es() {
    match Gpu::new_gles() {
        Ok(gpu) => check(&mut Capturer::with_gpu(gpu), 300),
        Err(e) => eprintln!("a_model_on_300_bones_with_opengl_es: skipped: {e:#}"),
    }
}
