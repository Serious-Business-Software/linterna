use assets3d::animation::RawEvent3d;
use assets3d::model::ModelAsset3d;
use devtools::assets::{check_game, pack_game, write_game};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("linterna_{tag}_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn glb_bytes(root: serde_json::Value, mut bin: Vec<u8>) -> Vec<u8> {
    let mut json_bytes = serde_json::to_vec(&root).expect("serialize gltf json");
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let total = 12 + 8 + json_bytes.len() + if bin.is_empty() { 0 } else { 8 + bin.len() };
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    if !bin.is_empty() {
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        out.extend_from_slice(&bin);
    }
    out
}

fn simple_triangle_glb(animated: bool) -> Vec<u8> {
    let mut bin = Vec::new();
    let pos: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let pos_off = bin.len();
    for v in pos {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    let pos_len = bin.len() - pos_off;

    let idx_off = bin.len();
    for i in [0u16, 1, 2] {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let idx_len = 6;

    if !animated {
        let root = json!({
            "asset": { "version": "2.0" },
            "buffers": [{ "byteLength": bin.len() }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": pos_off, "byteLength": pos_len },
                { "buffer": 0, "byteOffset": idx_off, "byteLength": idx_len }
            ],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
                  "min": [0, 0, 0], "max": [1, 1, 0] },
                { "bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR" }
            ],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 1 }] }],
            "nodes": [{ "name": "crate_mesh", "mesh": 0 }],
            "scenes": [{ "nodes": [0] }],
            "scene": 0
        });
        return glb_bytes(root, bin);
    }

    let j_off = bin.len();
    for _ in 0..3 {
        bin.extend_from_slice(&[0u8, 0, 0, 0]);
    }
    let j_len = bin.len() - j_off;

    let w_off = bin.len();
    for _ in 0..3 {
        for f in [1.0f32, 0.0, 0.0, 0.0] {
            bin.extend_from_slice(&f.to_le_bytes());
        }
    }
    let w_len = bin.len() - w_off;

    let ibm_off = bin.len();
    let id4: [f32; 16] = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    for f in id4 {
        bin.extend_from_slice(&f.to_le_bytes());
    }
    let ibm_len = bin.len() - ibm_off;

    let t_off = bin.len();
    for t in [0.0f32, 1.0] {
        bin.extend_from_slice(&t.to_le_bytes());
    }
    let t_len = bin.len() - t_off;

    let tr_off = bin.len();
    for f in [0.0f32, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bin.extend_from_slice(&f.to_le_bytes());
    }
    let tr_len = bin.len() - tr_off;

    let root = json!({
        "asset": { "version": "2.0" },
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": pos_off, "byteLength": pos_len },
            { "buffer": 0, "byteOffset": idx_off, "byteLength": idx_len },
            { "buffer": 0, "byteOffset": j_off, "byteLength": j_len },
            { "buffer": 0, "byteOffset": w_off, "byteLength": w_len },
            { "buffer": 0, "byteOffset": ibm_off, "byteLength": ibm_len },
            { "buffer": 0, "byteOffset": t_off, "byteLength": t_len },
            { "buffer": 0, "byteOffset": tr_off, "byteLength": tr_len }
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
              "min": [0, 0, 0], "max": [1, 1, 0] },
            { "bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR" },
            { "bufferView": 2, "componentType": 5121, "count": 3, "type": "VEC4" },
            { "bufferView": 3, "componentType": 5126, "count": 3, "type": "VEC4" },
            { "bufferView": 4, "componentType": 5126, "count": 1, "type": "MAT4" },
            { "bufferView": 5, "componentType": 5126, "count": 2, "type": "SCALAR", "min": [0.0], "max": [1.0] },
            { "bufferView": 6, "componentType": 5126, "count": 2, "type": "VEC3" }
        ],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0, "JOINTS_0": 2, "WEIGHTS_0": 3 }, "indices": 1 }] }],
        "nodes": [
            { "name": "hero", "mesh": 0, "skin": 0 },
            { "name": "root_bone" }
        ],
        "skins": [{ "inverseBindMatrices": 4, "joints": [1] }],
        "animations": [{
            "name": "run",
            "samplers": [{ "input": 5, "output": 6, "interpolation": "LINEAR" }],
            "channels": [{ "sampler": 0, "target": { "node": 1, "path": "translation" } }]
        }],
        "scenes": [{ "nodes": [0, 1] }],
        "scene": 0
    });
    glb_bytes(root, bin)
}

fn write_png_2x2(path: &Path) {
    let mut img = devtools::assets::Rgba::new(2, 2);
    img.px.fill(255);
    std::fs::write(path, devtools::assets::png_bytes(&img).expect("png")).expect("write png");
}

fn setup_facade_crate(dir: &Path) {
    std::fs::create_dir_all(dir.join("src")).expect("src dir");
    std::fs::create_dir_all(dir.join("art")).expect("art dir");
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"tmp_3d\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nlinterna = { path = \"../linterna\", features = [\"d3\"] }\n",
    )
    .expect("Cargo.toml");
}

#[test]
fn pure_3d_manifest_packs_l3d_and_models_rs_and_passes_check() {
    let tmp = TempDir::new("models3d_pure");
    let dir = tmp.path();
    setup_facade_crate(dir);
    std::fs::write(dir.join("art/crate_oak.glb"), simple_triangle_glb(false)).expect("glb");
    std::fs::write(
        dir.join("assets.json"),
        r#"{ "models": { "crate_oak": "art/crate_oak.glb" } }"#,
    )
    .expect("assets.json");

    let packed = pack_game(dir).expect("pack_game");
    assert_eq!(packed.models.len(), 1);
    write_game(dir, &packed).expect("write_game");

    let l3d = std::fs::read(dir.join("packed/models/crate_oak.l3d")).expect("read l3d");
    let decoded = ModelAsset3d::decode_l3d(&l3d).expect("decode packed l3d");
    assert_eq!(decoded.submeshes.len(), 1);

    let models_rs = std::fs::read_to_string(dir.join("src/models.rs")).expect("read models.rs");
    assert!(
        models_rs.contains("pub static MODELS: linterna::d3::ModelPack = linterna::d3::ModelPack")
    );
    assert!(models_rs.contains("include_bytes!(\"../packed/models/crate_oak.l3d\")"));
    assert!(
        models_rs.contains(
            "pub const CRATE_OAK: linterna::d3::Mesh3dId = linterna::d3::Mesh3dId { pack: &MODELS, index: 0 };"
        )
    );
    assert!(check_game(dir).expect("check_game").is_empty());

    std::fs::write(dir.join("src/models.rs"), "// stale\n").expect("corrupt models.rs");
    assert!(!check_game(dir).expect("check_game stale").is_empty());
}

#[test]
fn two_d_only_manifest_codegen_is_byte_identical() {
    let tmp_a = TempDir::new("models3d_2da");
    let tmp_b = TempDir::new("models3d_2db");
    for d in [tmp_a.path(), tmp_b.path()] {
        setup_facade_crate(d);
        write_png_2x2(&d.join("dot.png"));
        std::fs::write(
            d.join("assets.json"),
            r#"{ "images": { "dot": "dot.png" } }"#,
        )
        .expect("assets.json");
        let packed = pack_game(d).expect("pack 2d");
        assert!(packed.models.is_empty());
        write_game(d, &packed).expect("write 2d");
        assert!(!d.join("src/models.rs").exists());
        assert!(!d.join("packed/models").exists());
        assert!(check_game(d).expect("check 2d").is_empty());
    }
    assert_eq!(
        std::fs::read(tmp_a.path().join("src/sprites.rs")).unwrap(),
        std::fs::read(tmp_b.path().join("src/sprites.rs")).unwrap()
    );
    assert_eq!(
        std::fs::read(tmp_a.path().join("packed/page-0.png")).unwrap(),
        std::fs::read(tmp_b.path().join("packed/page-0.png")).unwrap()
    );
}

#[test]
fn model_events_encode_microseconds_sorted_and_reject_unknown_or_late_events() {
    let tmp = TempDir::new("models3d_events");
    let dir = tmp.path();
    setup_facade_crate(dir);
    std::fs::write(dir.join("art/hero.glb"), simple_triangle_glb(true)).expect("hero glb");

    std::fs::write(
        dir.join("assets.json"),
        r#"{
            "models": {
                "hero": {
                    "path": "art/hero.glb",
                    "events": {
                        "run": [
                            { "time": "0.75", "name": "step_b" },
                            { "time": "0.25", "name": "footstep" }
                        ]
                    },
                    "strict_extensions": false,
                    "ignore": []
                }
            }
        }"#,
    )
    .expect("assets.json");
    let packed = pack_game(dir).expect("pack hero");
    write_game(dir, &packed).expect("write hero");
    let l3d = std::fs::read(dir.join("packed/models/hero.l3d")).expect("read hero l3d");
    let decoded = ModelAsset3d::decode_l3d(&l3d).expect("decode hero l3d");
    assert_eq!(
        decoded.clips[0].events,
        vec![
            RawEvent3d {
                time_us: 250_000,
                name: "footstep".to_owned(),
            },
            RawEvent3d {
                time_us: 750_000,
                name: "step_b".to_owned(),
            },
        ]
    );

    std::fs::write(
        dir.join("assets.json"),
        r#"{
            "models": {
                "hero": {
                    "path": "art/hero.glb",
                    "events": { "jump": [{ "time": "0.25", "name": "land" }] }
                }
            }
        }"#,
    )
    .expect("unknown clip manifest");
    let err = pack_game(dir).unwrap_err().to_string();
    assert!(err.contains("jump") && err.contains("run"), "err={err}");

    std::fs::write(
        dir.join("assets.json"),
        r#"{
            "models": {
                "hero": {
                    "path": "art/hero.glb",
                    "events": { "run": [{ "time": "1.5", "name": "late" }] }
                }
            }
        }"#,
    )
    .expect("late event manifest");
    assert!(pack_game(dir).is_err());
}
