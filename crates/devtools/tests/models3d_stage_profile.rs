use assets3d::l3d2::L3dView;
use assets3d::l3d2_types::{L3d2Profile, TexFormat};
use devtools::assets::{Rgba, check_game, pack_game, png_bytes, write_game};
use devtools::models3d_pack::{
    MODEL_STAGE_ENV, MODEL_STAGE_RUSTFLAGS, PackedModel, model_stage_root, model_stage_rustflags,
    models_table, stage_models_for_profile,
};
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

fn textured_triangle_glb() -> Vec<u8> {
    let mut tex = Rgba::new(4, 4);
    for y in 0..4u32 {
        for x in 0..4u32 {
            let i = ((y * 4 + x) * 4) as usize;
            tex.px[i..i + 4].copy_from_slice(&[(x * 60) as u8, (y * 60) as u8, 128, 255]);
        }
    }
    let tex_png = png_bytes(&tex).expect("encode tex png");

    let mut bin = Vec::new();
    let pos_off = bin.len();
    for v in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    let pos_len = bin.len() - pos_off;

    let uv_off = bin.len();
    for v in [0.0f32, 0.0, 1.0, 0.0, 0.0, 1.0] {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    let uv_len = bin.len() - uv_off;

    let idx_off = bin.len();
    for i in [0u16, 1, 2] {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let idx_len = 6;

    let img_off = bin.len();
    bin.extend_from_slice(&tex_png);
    let img_len = tex_png.len();
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }

    let root = json!({
        "asset": { "version": "2.0" },
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": pos_off, "byteLength": pos_len },
            { "buffer": 0, "byteOffset": uv_off, "byteLength": uv_len },
            { "buffer": 0, "byteOffset": idx_off, "byteLength": idx_len },
            { "buffer": 0, "byteOffset": img_off, "byteLength": img_len }
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
              "min": [0, 0, 0], "max": [1, 1, 0] },
            { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC2" },
            { "bufferView": 2, "componentType": 5123, "count": 3, "type": "SCALAR" }
        ],
        "images": [{ "bufferView": 3, "mimeType": "image/png" }],
        "textures": [{ "source": 0 }],
        "materials": [{
            "pbrMetallicRoughness": {
                "baseColorTexture": { "index": 0 }
            }
        }],
        "meshes": [{
            "primitives": [{
                "attributes": { "POSITION": 0, "TEXCOORD_0": 1 },
                "indices": 2,
                "material": 0
            }]
        }],
        "nodes": [{ "name": "crate_oak", "mesh": 0 }],
        "scenes": [{ "nodes": [0] }],
        "scene": 0
    });
    glb_bytes(root, bin)
}

fn setup_facade_crate(dir: &Path) {
    std::fs::create_dir_all(dir.join("src")).expect("src dir");
    std::fs::create_dir_all(dir.join("art")).expect("art dir");
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"tmp_stage\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
         [dependencies]\nlinterna = { path = \"../linterna\", features = [\"d3\"] }\n",
    )
    .expect("Cargo.toml");
}

#[test]
fn models_table_emits_cfg_gated_stage_include_and_preserves_portable_include() {
    let models = [PackedModel {
        name: "crate_oak".to_owned(),
        l3d: Vec::new(),
        warnings: Vec::new(),
    }];
    let text = models_table(&models, "linterna::game").expect("models_table");
    assert!(
        text.contains("#[allow(unexpected_cfgs)]"),
        "expected unexpected_cfgs allow:\n{text}"
    );
    assert!(
        text.contains(
            concat!(
                "#",
                "[cfg(not(linterna_model_stage))]\n        include_bytes!(\"../packed/models/crate_oak.l3d\"),"
            )
        ),
        "missing portable include:\n{text}"
    );
    assert!(
        text.contains(
            concat!(
                "#",
                "[cfg(linterna_model_stage)]\n        include_bytes!(concat!(env!(\"LINTERNA_MODEL_STAGE\"), \"/\", env!(\"CARGO_PKG_NAME\"), \"/crate_oak.l3d\")),"
            )
        ),
        "missing staged include:\n{text}"
    );
    assert_eq!(MODEL_STAGE_ENV, "LINTERNA_MODEL_STAGE");
    assert_eq!(
        MODEL_STAGE_RUSTFLAGS,
        "--cfg linterna_model_stage --check-cfg=cfg(linterna_model_stage)"
    );
    assert_eq!(model_stage_rustflags(None), MODEL_STAGE_RUSTFLAGS);
    assert_eq!(model_stage_rustflags(Some("   ")), MODEL_STAGE_RUSTFLAGS);
    assert_eq!(
        model_stage_rustflags(Some("-C lto")),
        format!("-C lto {MODEL_STAGE_RUSTFLAGS}")
    );
    assert_eq!(
        model_stage_root(Path::new("/ws"), "my_game", L3d2Profile::DesktopBc),
        PathBuf::from("/ws/target/linterna-model-stage/desktop-bc/my_game")
    );
    assert_eq!(
        model_stage_root(Path::new("/ws"), "my_game", L3d2Profile::MobileEtc2),
        PathBuf::from("/ws/target/linterna-model-stage/mobile-etc2/my_game")
    );
}

#[test]
fn stage_models_for_profile_writes_compressed_packs_without_mutating_packed_models() {
    let tmp = TempDir::new("models3d_stage");
    let game_dir = tmp.path().join("game");
    let stage_bc = tmp.path().join("stage_bc");
    let stage_etc2 = tmp.path().join("stage_etc2");
    setup_facade_crate(&game_dir);
    std::fs::write(game_dir.join("art/crate_oak.glb"), textured_triangle_glb()).expect("glb");
    std::fs::write(
        game_dir.join("assets.json"),
        r#"{ "models": { "crate_oak": "art/crate_oak.glb" } }"#,
    )
    .expect("assets.json");

    let packed = pack_game(&game_dir).expect("pack portable");
    write_game(&game_dir, &packed).expect("write portable");
    let tracked_path = game_dir.join("packed/models/crate_oak.l3d");
    let tracked_bytes = std::fs::read(&tracked_path).expect("read tracked");
    let portable_view = L3dView::parse(&tracked_bytes).expect("parse portable");
    assert_eq!(portable_view.header().profile, L3d2Profile::Portable);
    let portable_sim = portable_view.chunk_bytes(*b"SIM0").expect("portable sim0");

    std::fs::create_dir_all(&stage_bc).expect("create stage_bc");
    std::fs::write(stage_bc.join("stale_old.l3d"), b"stale").expect("write stale");

    let out_bc = stage_models_for_profile(&game_dir, &stage_bc, L3d2Profile::DesktopBc)
        .expect("stage bc")
        .expect("should return Some");
    assert_eq!(out_bc, stage_bc);
    assert!(!stage_bc.join("stale_old.l3d").exists());

    let out_etc2 = stage_models_for_profile(&game_dir, &stage_etc2, L3d2Profile::MobileEtc2)
        .expect("stage etc2")
        .expect("should return Some");
    assert_eq!(out_etc2, stage_etc2);

    assert_eq!(
        std::fs::read(&tracked_path).expect("re-read tracked"),
        tracked_bytes
    );
    assert!(check_game(&game_dir).expect("check_game").is_empty());

    let bc_bytes = std::fs::read(stage_bc.join("crate_oak.l3d")).expect("read bc");
    let etc2_bytes = std::fs::read(stage_etc2.join("crate_oak.l3d")).expect("read etc2");
    let bc_view = L3dView::parse(&bc_bytes).expect("parse bc");
    let etc2_view = L3dView::parse(&etc2_bytes).expect("parse etc2");

    assert_eq!(bc_view.header().profile, L3d2Profile::DesktopBc);
    assert_eq!(etc2_view.header().profile, L3d2Profile::MobileEtc2);
    assert_eq!(
        bc_view.meta().expect("bc meta").textures[0].format,
        TexFormat::Bc1Srgb
    );
    assert_eq!(
        etc2_view.meta().expect("etc2 meta").textures[0].format,
        TexFormat::Etc2Rgb8Srgb
    );

    assert_eq!(
        bc_view.header().sim_sha256,
        portable_view.header().sim_sha256
    );
    assert_eq!(
        etc2_view.header().sim_sha256,
        portable_view.header().sim_sha256
    );
    assert_eq!(
        bc_view.header().sim_fingerprint,
        portable_view.header().sim_fingerprint
    );
    assert_eq!(
        etc2_view.header().sim_fingerprint,
        portable_view.header().sim_fingerprint
    );
    assert_eq!(
        bc_view.chunk_bytes(*b"SIM0").expect("bc sim0"),
        portable_sim
    );
    assert_eq!(
        etc2_view.chunk_bytes(*b"SIM0").expect("etc2 sim0"),
        portable_sim
    );
    assert_ne!(
        bc_view.header().render_fingerprint,
        portable_view.header().render_fingerprint
    );
    assert_ne!(
        etc2_view.header().render_fingerprint,
        portable_view.header().render_fingerprint
    );
}

#[test]
fn stage_models_for_profile_returns_none_for_2d_or_manifestless_crates() {
    let tmp = TempDir::new("models3d_stage_none");
    let bare = tmp.path().join("bare");
    let only_2d = tmp.path().join("only_2d");
    let stage = tmp.path().join("stage");
    std::fs::create_dir_all(&bare).expect("bare");
    assert_eq!(
        stage_models_for_profile(&bare, &stage, L3d2Profile::DesktopBc).expect("bare stage"),
        None
    );
    assert!(!stage.exists());

    setup_facade_crate(&only_2d);
    let mut dot = Rgba::new(2, 2);
    dot.px.fill(255);
    std::fs::write(only_2d.join("dot.png"), png_bytes(&dot).expect("png")).expect("write dot");
    std::fs::write(
        only_2d.join("assets.json"),
        r#"{ "images": { "dot": "dot.png" } }"#,
    )
    .expect("assets.json");
    assert_eq!(
        stage_models_for_profile(&only_2d, &stage, L3d2Profile::MobileEtc2).expect("2d stage"),
        None
    );
    assert!(!stage.exists());
}
