//! Boxes of wax as packed models, with and without the light that goes into it, and scenes with a light behind them.
#![allow(dead_code)]

use assets3d::{ClothRules3d, JointRules3d, ModelAsset3d, Subsurface3d};
use devtools::models3d::prepare_model_for_pack;
use devtools::models3d_cook::{ModelPackOptions, cook_model_with_subsurface};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, DrawSlice3d, Environment3d, LampShadows3d, Light3dKind,
    Material3d, Mesh3dId, ModelPack, Pose3d, Projection3d,
};
use game::{Color, DrawList};
use render::capture::Capturer;
use render::d3::SubsurfaceStats3d;
use serde_json::{Value, json};

pub const SIZE: [u32; 2] = [96, 96];
/// Red goes 0.2 into the wax, green half as far and blue a quarter.
const WAX: Subsurface3d = Subsurface3d {
    material: 0,
    through: 65535,
    tint: [65535; 3],
    color: [24109, 8869, 1200],
    distance: 200_000,
};

/// A closed box that is 2 wide and high, on one bone if it has a skin.
fn glb(thick: f32, skinned: bool, alpha: &str) -> Vec<u8> {
    let (mut pos, mut normal) = (Vec::new(), Vec::new());
    for (axis, side) in (0..6).map(|i| (i / 2, if i % 2 == 0 { 1.0f32 } else { -1.0 })) {
        for (a, b) in [(-1.0, -1.0), (side, -side), (1.0, 1.0), (-side, side)] {
            let mut p = [0.0f32; 3];
            (p[axis], p[(axis + 1) % 3], p[(axis + 2) % 3]) = (side, a, b);
            let mut n = [0.0f32; 3];
            n[axis] = side;
            pos.extend([p[0], p[1], p[2] * thick / 2.0]);
            normal.extend(n);
        }
    }
    let floats = |v: &[f32]| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
    let shorts = |v: &[u16]| v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>();
    let faces: Vec<u16> = (0..6)
        .flat_map(|f| [0, 1, 2, 0, 2, 3].map(|i| 4 * f + i))
        .collect();
    let back = Mat::IDENTITY;
    let parts = [
        floats(&pos),
        floats(&normal),
        shorts(&faces),
        shorts(&[0; 4 * 24]),
        floats(&[1.0, 0.0, 0.0, 0.0].repeat(24)),
        floats(&back.0),
    ];
    let (mut bin, mut views) = (Vec::new(), Vec::new());
    for part in parts {
        views.push(json!({ "buffer": 0, "byteOffset": bin.len(), "byteLength": part.len() }));
        bin.extend(part);
    }
    let mut part = json!({
        "attributes": { "POSITION": 0, "NORMAL": 1 }, "indices": 2, "material": 0
    });
    let mut nodes = vec![json!({ "name": "body", "mesh": 0 })];
    if skinned {
        part["attributes"]["JOINTS_0"] = json!(3);
        part["attributes"]["WEIGHTS_0"] = json!(4);
        nodes[0]["skin"] = json!(0);
        nodes.push(json!({ "name": "bone" }));
    }
    let scene: Vec<usize> = (0..nodes.len()).collect();
    let mut root = json!({
        "asset": { "version": "2.0", "extras": { "renderForward": "-Z" } },
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": views,
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 24, "type": "VEC3",
              "min": [-1, -1, -thick / 2.0], "max": [1, 1, thick / 2.0] },
            { "bufferView": 1, "componentType": 5126, "count": 24, "type": "VEC3" },
            { "bufferView": 2, "componentType": 5123, "count": 36, "type": "SCALAR" },
            { "bufferView": 3, "componentType": 5123, "count": 24, "type": "VEC4" },
            { "bufferView": 4, "componentType": 5126, "count": 24, "type": "VEC4" },
            { "bufferView": 5, "componentType": 5126, "count": 1, "type": "MAT4" },
        ],
        "materials": [{ "alphaMode": alpha, "doubleSided": false,
            "pbrMetallicRoughness": { "metallicFactor": 0, "roughnessFactor": 1 } }],
        "meshes": [{ "primitives": [part] }],
        "nodes": nodes,
        "scenes": [{ "nodes": scene }],
        "scene": 0,
    });
    if skinned {
        root["skins"] = json!([{ "joints": [1], "inverseBindMatrices": 5 }]);
    }
    file(&root, &bin)
}

struct Mat([f32; 16]);
impl Mat {
    const IDENTITY: Mat = Mat([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);
}

fn file(root: &Value, bin: &[u8]) -> Vec<u8> {
    let mut text = root.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let total = 28 + text.len() + bin.len();
    let mut out = b"glTF".to_vec();
    for word in [2, total as u32, text.len() as u32, 0x4E4F_534A] {
        out.extend(word.to_le_bytes());
    }
    out.extend(text);
    for word in [bin.len() as u32, 0x004E_4942] {
        out.extend(word.to_le_bytes());
    }
    out.extend(bin);
    out
}

/// What a box is made of and how it is drawn.
#[derive(Clone, Copy)]
pub struct Slab {
    pub thick: f32,
    pub wax: bool,
    pub skinned: bool,
    pub alpha: &'static str,
}

impl Slab {
    pub const THIN: Slab = Slab {
        thick: 0.1,
        wax: true,
        skinned: false,
        alpha: "OPAQUE",
    };

    pub fn plain(self) -> Slab {
        Slab { wax: false, ..self }
    }

    pub fn mesh(self) -> Mesh3dId {
        let bytes = glb(self.thick, self.skinned, self.alpha);
        let (mut model, _, _) = ModelAsset3d::from_glb_for_pack(&bytes, true).unwrap();
        prepare_model_for_pack(&mut model).unwrap();
        let (options, rules) = (ModelPackOptions::default(), JointRules3d::default());
        let wax: &[Subsurface3d] = if self.wax { &[WAX] } else { &[] };
        let cloth = ClothRules3d::default();
        let cooked = cook_model_with_subsurface(&model, &options, false, &rules, &cloth, wax);
        let blob: &'static [u8] = Vec::leak(cooked.unwrap().0);
        let blobs = Vec::leak(vec![blob]);
        let pack = Box::leak(Box::new(ModelPack { blobs }));
        Mesh3dId { pack, index: 0 }
    }

    pub fn item(self, material: Option<Material3d>) -> DrawItem3d {
        let (mesh, pose) = (self.mesh(), pose([0; 3]));
        let (scale, cast_shadows) = (Vec3Fx::ONE, true);
        match self.skinned {
            false => DrawItem3d::Mesh {
                pose,
                scale,
                mesh,
                submesh: None,
                material_override: material,
                cast_shadows,
            },
            true => DrawItem3d::SkinnedMesh {
                pose,
                scale,
                mesh,
                group_mask: u64::MAX,
                skin_pose: DrawSlice3d::default(),
                morph_weights: DrawSlice3d::default(),
                material_override: material,
                cast_shadows,
            },
        }
    }
}

/// In tenths.
pub fn at([x, y, z]: [i32; 3]) -> WorldPos3 {
    WorldPos3::from_units(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10))
}

fn pose(place: [i32; 3]) -> Pose3d {
    Pose3d {
        pos: at(place),
        rot: QuatFx::IDENTITY,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lamp {
    Sun,
    Point,
    Spot,
}

/// The item from the front, with a white lamp behind it and nothing else that shines.
pub fn lit_from_behind(item: DrawItem3d, lamp: Lamp, shadows: bool) -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(40),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    list.set_camera(Camera3d::look_at(
        at([0, 0, 30]),
        at([0; 3]),
        Vec3Fx::Y,
        projection,
    ));
    list.set_environment(Environment3d {
        ambient_intensity: Fx::ZERO,
        ..Environment3d::default()
    });
    let (pos, range) = (at([0, 0, -30]), Fx::from_int(20));
    let kind = match lamp {
        Lamp::Sun => Light3dKind::Directional {
            direction: Vec3Fx::Z,
        },
        Lamp::Point => Light3dKind::Point { pos, range },
        Lamp::Spot => Light3dKind::Spot {
            pos,
            range,
            direction: Vec3Fx::Z,
            inner_cone: Angle::from_degrees(25),
            outer_cone: Angle::from_degrees(35),
        },
    };
    let strong = if lamp == Lamp::Sun { 3 } else { 30 };
    list.push(
        1,
        DrawItem3d::Light {
            kind,
            color: Color::White,
            intensity: Fx::from_int(strong),
            shadows,
        },
    );
    if lamp != Lamp::Sun {
        list.set_lamp_shadows(LampShadows3d::default());
    }
    list.push(2, item);
    list
}

pub fn draw(cap: &mut Capturer, list: &DrawList3d) -> (Vec<u8>, SubsurfaceStats3d) {
    let picture = cap.capture_3d(list, &DrawList::default(), SIZE).unwrap();
    (picture.pixels, cap.composer().d3().subsurface_stats())
}

/// The color in the middle of a picture.
pub fn middle(pixels: &[u8]) -> [u8; 3] {
    let at = ((SIZE[1] / 2 * SIZE[0] + SIZE[0] / 2) * 4) as usize;
    [pixels[at], pixels[at + 1], pixels[at + 2]]
}
