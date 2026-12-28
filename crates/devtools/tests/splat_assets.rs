//! `cargo xtask assets` packs the `splats` of `assets.json`, and takes them away again.

use assets3d::SplatCloudAsset3d;
use devtools::assets::{check_game, pack_game, read_manifest, write_game};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// A game crate of its own for each test, taken away at the end.
struct Crate(PathBuf);

impl Crate {
    fn new(manifest: &str) -> Crate {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("linterna_splat_assets_{}_{n}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"scan\"\n").unwrap();
        std::fs::write(dir.join("scan.ply"), ply(4)).unwrap();
        let made = Crate(dir);
        made.manifest(manifest);
        made
    }

    fn manifest(&self, text: &str) {
        std::fs::write(self.0.join("assets.json"), text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.0.join(path)).unwrap()
    }

    fn cloud(&self, name: &str) -> SplatCloudAsset3d {
        let path = self.0.join(format!("packed/splats/{name}.l3d"));
        SplatCloudAsset3d::decode(&std::fs::read(path).unwrap()).unwrap()
    }
}

impl Drop for Crate {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Solid grey splats at x = 0, 1, 2 and so on, each exp(-2) wide.
fn ply(count: usize) -> String {
    let names =
        "x y z f_dc_0 f_dc_1 f_dc_2 opacity scale_0 scale_1 scale_2 rot_0 rot_1 rot_2 rot_3";
    let property = |n| format!("property float {n}\n");
    let properties: String = names.split(' ').map(property).collect();
    let row = |i| format!("{i} 0 0 0 0 0 9 -2 -2 -2 1 0 0 0\n");
    let rows: String = (0..count).map(row).collect();
    format!("ply\nformat ascii 1.0\nelement vertex {count}\n{properties}end_header\n{rows}")
}

fn pack(dir: &Path) -> Vec<String> {
    let packed = pack_game(dir).unwrap();
    write_game(dir, &packed).unwrap();
    let warnings = packed.splats.iter().flat_map(|s| s.warnings.clone());
    warnings.collect()
}

#[test]
fn clouds_are_packed_listed_and_checked() {
    let game = Crate::new(
        r#"{ "splats": {
            "statue": { "path": "scan.ply", "max_splats": 3, "scale": 2.0, "up": "y" },
            "garden": "scan.ply"
        } }"#,
    );
    let stale = check_game(&game.0).unwrap();
    assert!(stale.iter().any(|p| p.ends_with("garden.l3d")), "{stale:?}");
    let warnings = pack(&game.0);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].starts_with("splats statue: left out 1 of 4 splats"));
    assert_eq!(game.cloud("garden").splats.len(), 4);
    assert_eq!(game.cloud("statue").splats.len(), 3);
    assert!(check_game(&game.0).unwrap().is_empty());
    let table = game.read("src/splats.rs");
    for line in [
        "pub static SPLATS: game::d3::SplatPack = game::d3::SplatPack {",
        "        include_bytes!(\"../packed/splats/garden.l3d\"),",
        // exp(-2) is 8869 / 65536, and the last splat is at 3.
        "        [[-8869, -8869, -8869], [205477, 8869, 8869]],",
        "pub const GARDEN: game::d3::SplatCloud3dId = game::d3::SplatCloud3dId { pack: &SPLATS, index: 0 };",
        "pub const STATUE: game::d3::SplatCloud3dId = game::d3::SplatCloud3dId { pack: &SPLATS, index: 1 };",
    ] {
        assert!(table.contains(line), "{line}\n{table}");
    }
}

#[test]
fn clouds_that_are_gone_are_removed_but_nothing_written_by_hand_is() {
    let game = Crate::new(r#"{ "splats": { "a": "scan.ply", "b": "scan.ply" } }"#);
    pack(&game.0);
    let note = game.0.join("packed/splats/note.txt");
    std::fs::write(&note, "mine").unwrap();
    game.manifest(r#"{ "splats": { "b": "scan.ply" } }"#);
    assert_eq!(check_game(&game.0).unwrap().len(), 2);
    pack(&game.0);
    assert!(!game.0.join("packed/splats/a.l3d").exists());
    game.manifest("{}");
    pack(&game.0);
    assert!(!game.0.join("src/splats.rs").exists());
    assert!(note.exists());
    std::fs::write(game.0.join("src/splats.rs"), "// mine").unwrap();
    assert!(check_game(&game.0).unwrap().is_empty());
    pack(&game.0);
    assert_eq!(game.read("src/splats.rs"), "// mine");
}

#[test]
fn a_manifest_that_makes_no_sense_is_refused() {
    let problem = |splats: &str| {
        let text = format!("{{ \"splats\": {splats} }}");
        format!("{:#}", read_manifest(&text).unwrap_err())
    };
    assert!(problem(r#"{ "splats": "a.ply" }"#).contains("splat name"));
    assert!(problem(r#"{ "Garden": "a.ply" }"#).contains("splat name"));
    assert!(problem(r#"{ "a": "../a.ply" }"#).contains("inside the game crate"));
    assert!(problem(r#"{ "a": "/a.ply" }"#).contains("inside the game crate"));
    assert!(problem(r#"{ "a": "a.spz" }"#).contains(".ply"));
    assert!(problem(r#"{ "a": { "path": "a.ply", "max_splats": 0 } }"#).contains("max_splats"));
    for bad in [r#""up": "x""#, r#""max_splats": -1"#, r#""lods": 2"#] {
        let text = format!("{{ \"splats\": {{ \"a\": {{ \"path\": \"a.ply\", {bad} }} }} }}");
        assert!(read_manifest(&text).is_err(), "{bad}");
    }
}

#[test]
fn a_file_that_cannot_be_packed_is_named() {
    let game = Crate::new(r#"{ "splats": { "garden": "mesh.ply" } }"#);
    let problem = || format!("{:#}", pack_game(&game.0).err().unwrap());
    assert!(
        problem().starts_with("splats garden: mesh.ply"),
        "{}",
        problem()
    );
    let mesh = ply(1).replace("opacity", "red");
    std::fs::write(game.0.join("mesh.ply"), mesh).unwrap();
    assert!(problem().contains("no opacity"), "{}", problem());
}
