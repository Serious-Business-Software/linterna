//! From a scan and a model on disk to a cloud that bends with the model's skeleton, in the light of a scene.

mod support {
    pub mod arm_glb;
    pub mod live_splats;
}
use devtools::assets::{pack_game, write_game};
use fixed::{Angle, Fx, QuatFx, Vec3Fx};
use game::d3::{
    DrawItem3d, DrawList3d, Mesh3dId, ModelPack, SplatCloud3dId, SplatLight3d, SplatPack,
};
use render::capture::Capturer;
use render::readback::RgbaImage;
use skel3d::{Skeleton3d, SkeletonData3d};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use support::arm_glb::ARM;
use support::live_splats::*;

/// White discs that cover the front of the arm: 0.4 units wide and 3 high.
fn ply() -> String {
    let names =
        "x y z f_dc_0 f_dc_1 f_dc_2 opacity scale_0 scale_1 scale_2 rot_0 rot_1 rot_2 rot_3";
    let properties: String = names
        .split(' ')
        .map(|n| format!("property float {n}\n"))
        .collect();
    let row = |i: usize| {
        let (x, y) = (
            (i % 9) as f32 * 0.05 - 0.2,
            (i / 9) as f32 * 0.05 + ARM.root[1],
        );
        format!("{x} {y} 0 1.5 1.5 1.5 9 -3.8 -3.8 -7 1 0 0 0\n")
    };
    let rows: String = (0..9 * 61).map(row).collect();
    let count = 9 * 61;
    format!("ply\nformat ascii 1.0\nelement vertex {count}\n{properties}end_header\n{rows}")
}

/// The cloud, the model and its skeleton, as a game has them after `cargo xtask assets`.
fn packed() -> &'static (SplatCloud3dId, Mesh3dId, SkeletonData3d) {
    static MADE: OnceLock<(SplatCloud3dId, Mesh3dId, SkeletonData3d)> = OnceLock::new();
    MADE.get_or_init(|| {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("linterna_splats_from_files_{}_{n}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"scan\"\n").unwrap();
        std::fs::write(dir.join("hero.glb"), ARM.glb()).unwrap();
        std::fs::write(dir.join("hero.ply"), ply()).unwrap();
        let manifest = r#"{
            "models": { "hero": "hero.glb" },
            "splats": { "hero_scan": { "path": "hero.ply", "up": "y", "lit": true, "skin": "hero" } }
        }"#;
        std::fs::write(dir.join("assets.json"), manifest).unwrap();
        let assets = pack_game(&dir).unwrap();
        assert!(assets.splats[0].warnings.is_empty());
        write_game(&dir, &assets).unwrap();
        let read = |path: &str| -> &'static [u8] { Vec::leak(std::fs::read(dir.join(path)).unwrap()) };
        let cloud = read("packed/splats/hero_scan.l3d");
        let model = read("packed/models/hero.l3d");
        std::fs::remove_dir_all(&dir).unwrap();
        let splats = Box::leak(Box::new(SplatPack {
            blobs: Vec::leak(vec![cloud]),
            bounds: Vec::leak(vec![assets.splats[0].bounds]),
        }));
        let models = Box::leak(Box::new(ModelPack {
            blobs: Vec::leak(vec![model]),
        }));
        let bundle = assets3d::L3dSimBundle::decode(model).unwrap();
        (
            SplatCloud3dId { pack: splats, index: 0 },
            Mesh3dId { pack: models, index: 0 },
            SkeletonData3d::from_sim(&bundle).unwrap(),
        )
    })
}

/// The arm with its upper half turned to the left by `degrees`.
fn bent(degrees: i32) -> Skeleton3d {
    let (.., rig) = packed();
    let mut skeleton = Skeleton3d::new();
    let mut pose = skeleton.evaluate(rig);
    let upper = rig.bones().iter().position(|b| b.name == "upper").unwrap();
    pose.local[upper].rot = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(degrees));
    skeleton.set_pose_override(Some(pose));
    skeleton
}

fn scan(degrees: i32, light: Option<SplatLight3d>, direction: Vec3Fx) -> RgbaImage {
    let (cloud, _, rig) = packed();
    let mut list = seen_from(at(0, 150, 0), flat());
    list.push(1, sun(direction, false));
    let mut item = live(*cloud, at(0, 0, -300), light);
    let bones = bent(degrees).skin_pose(rig, &mut list);
    if let DrawItem3d::LiveSplatCloud { skin_pose, .. } = &mut item {
        *skin_pose = bones;
    }
    list.push(2, item);
    picture(&mut Capturer::new().unwrap(), &list)
}

fn mesh(degrees: i32) -> RgbaImage {
    let (_, mesh, rig) = packed();
    let mut list: DrawList3d = seen_from(at(0, 150, 0), flat());
    list.push(1, sun(way(0, 0, -100), false));
    let root = game::d3::Pose3d {
        pos: at(0, 0, -300),
        rot: QuatFx::IDENTITY,
    };
    bent(degrees).draw(2, root, Vec3Fx::ONE, *mesh, rig, &mut list);
    picture(&mut Capturer::new().unwrap(), &list)
}

/// The pixels that are brighter than half of what the middle of the thing is, which is white or grey on black.
fn shape(image: &RgbaImage, half: u8) -> Vec<bool> {
    let (w, h) = (SIZE[0], SIZE[1]);
    let all = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
    all.map(|(x, y)| image.pixel(x, y)[1] > half).collect()
}

#[test]
fn a_scan_bends_as_its_model_does() {
    for degrees in [0, 40, 90, -120] {
        let (scan, mesh) = (
            shape(&scan(degrees, None, way(0, 0, -100)), 140),
            shape(&mesh(degrees), 60),
        );
        let count = |s: &[bool]| s.iter().filter(|v| **v).count();
        let both = scan.iter().zip(&mesh).filter(|(a, b)| **a && **b).count();
        let any = scan.iter().zip(&mesh).filter(|(a, b)| **a || **b).count();
        assert!(count(&mesh) > 700, "{degrees}: {}", count(&mesh));
        // Splats have soft sides that reach a little beyond the mesh, all along a strip 16 pixels wide.
        assert!(both as f32 > any as f32 * 0.7, "{degrees}: {both} of {any}");
    }
    let [still, bent] = [0, 90].map(|d| shape(&scan(d, None, way(0, 0, -100)), 140));
    assert_ne!(still, bent);
}

#[test]
fn it_takes_the_light_of_the_scene_as_it_is_bent() {
    let light = Some(SplatLight3d {
        baked: Fx::ZERO,
        strength: Fx::ONE,
        ..SplatLight3d::default()
    });
    let lower = |i: &RgbaImage| i.pixel(80, 110)[1];
    let front = scan(90, light, way(0, 0, -100));
    let side = scan(90, light, way(-100, 0, -30));
    assert!(lower(&front) > 150 && lower(&side) < lower(&front) - 60);
}
