//! `assets.json` can say that a cloud of splats is for the lights of a game, where it stands, and whose bones move it.

mod support {
    pub mod arm_glb;
}
use assets3d::{SplatCloudAsset3d, SplatFacing3d, SplatSkin3d};
use devtools::assets::{check_game, pack_game, read_manifest, write_game};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use support::arm_glb::{ARM, Arm};

/// A game crate of its own for each test, taken away at the end.
struct Crate(PathBuf);

impl Crate {
    fn new(manifest: &str) -> Crate {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("linterna_splat_manifest_{}_{n}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"scan\"\n").unwrap();
        std::fs::write(dir.join("hero.glb"), ARM.glb()).unwrap();
        std::fs::write(dir.join("hero.ply"), ply()).unwrap();
        let made = Crate(dir);
        made.manifest(manifest);
        made
    }

    fn manifest(&self, text: &str) {
        std::fs::write(self.0.join("assets.json"), text).unwrap();
    }

    fn pack(&self) -> Vec<String> {
        let packed = pack_game(&self.0).unwrap();
        write_game(&self.0, &packed).unwrap();
        packed.splats.into_iter().flat_map(|s| s.warnings).collect()
    }

    fn cloud(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.0.join(format!("packed/splats/{name}.l3d"))).unwrap()
    }
}

impl Drop for Crate {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Discs across z up the arm, but lying along z: a quarter turn puts them on it.
fn ply() -> String {
    let names =
        "x y z f_dc_0 f_dc_1 f_dc_2 opacity scale_0 scale_1 scale_2 rot_0 rot_1 rot_2 rot_3";
    let properties: String = names
        .split(' ')
        .map(|n| format!("property float {n}\n"))
        .collect();
    let row = |i: usize| {
        format!(
            "0 {} 0.0{} 0 0 0 9 -6 -3 -3 1 0 0 0\n",
            i as f32 * 0.1 + 0.55,
            i % 5
        )
    };
    let rows: String = (0..29).map(row).collect();
    format!("ply\nformat ascii 1.0\nelement vertex 29\n{properties}end_header\n{rows}")
}

const HERO: &str = r#"{
    "models": { "hero": "hero.glb" },
    "splats": {
        "hero_scan": { "path": "hero.ply", "up": "y", "turn": 90, "move": [0.1, 0, 0], "lit": true, "skin": "hero" },
        "plain": { "path": "hero.ply", "up": "y" }
    }
}"#;

#[test]
fn a_cloud_gets_only_what_is_asked_for() {
    let game = Crate::new(HERO);
    assert_eq!(game.pack(), [""; 0]);
    let (hero, plain) = (game.cloud("hero_scan"), game.cloud("plain"));
    let facings = SplatFacing3d::decode(&hero, 29).unwrap();
    // The discs faced along x and were turned to face along z.
    assert!(
        facings
            .iter()
            .all(|f| f.sure > 200 && f.around.map(|v| v.abs_diff(128) < 3) == [true; 2])
    );
    let skin = SplatSkin3d::decode(&hero, 29).unwrap().unwrap();
    assert_eq!((skin.from_rest.len(), skin.splats.len()), (2, 29));
    let x = |bytes: &[u8]| {
        f32::from_bits(SplatCloudAsset3d::decode(bytes).unwrap().blocks[0].origin[0])
    };
    assert!((x(&hero) - 0.1).abs() < 0.001 && x(&plain) == 0.0);
    assert!(SplatFacing3d::decode(&plain, 29).unwrap().is_empty());
    assert!(SplatSkin3d::decode(&plain, 29).unwrap().is_none());
    let same = SplatCloudAsset3d::decode(&plain).unwrap().encode().unwrap();
    assert!(same == plain, "the bytes of a pack without the settings");
}

#[test]
fn a_cloud_is_stale_when_the_model_that_moves_it_changes() {
    let game = Crate::new(HERO);
    game.pack();
    assert!(check_game(&game.0).unwrap().is_empty());
    let higher = Arm {
        root: [0.0, 0.7, 0.0],
        ..ARM
    };
    std::fs::write(game.0.join("hero.glb"), higher.glb()).unwrap();
    let stale = check_game(&game.0).unwrap();
    assert!(
        stale.iter().any(|p| p.ends_with("hero_scan.l3d")),
        "{stale:?}"
    );
    assert!(!stale.iter().any(|p| p.ends_with("plain.l3d")), "{stale:?}");
    game.pack();
    assert!(check_game(&game.0).unwrap().is_empty());
}

#[test]
fn what_is_wrong_is_named() {
    let game = Crate::new(&HERO.replace(r#""skin": "hero""#, r#""skin": "villain""#));
    let problem = || format!("{:#}", pack_game(&game.0).err().unwrap());
    let found = problem();
    assert!(found.starts_with("splats hero_scan: hero.ply"), "{found}");
    assert!(
        found.contains("skin \"villain\" is not one of the models"),
        "{found}"
    );
    std::fs::write(game.0.join("hero.glb"), Arm { skin: false, ..ARM }.glb()).unwrap();
    game.manifest(HERO);
    assert!(
        problem().contains("skin \"hero\": its model has no skin"),
        "{}",
        problem()
    );
    game.manifest(&HERO.replace(r#""turn": 90"#, r#""turn": 900"#));
    assert!(problem().contains("turn must be"), "{}", problem());
    for bad in [r#""turn": "left""#, r#""move": [1, 2]"#, r#""lit": 1"#] {
        let text = format!("{{ \"splats\": {{ \"a\": {{ \"path\": \"a.ply\", {bad} }} }} }}");
        assert!(read_manifest(&text).is_err(), "{bad}");
    }
    // A scan that was not laid over its model.
    std::fs::write(game.0.join("hero.glb"), ARM.glb()).unwrap();
    game.manifest(&HERO.replace("[0.1, 0, 0]", "[4, 0, 0]"));
    let warnings = game.pack();
    assert!(
        warnings[0].starts_with("splats hero_scan: 29 of 29 splats lie away"),
        "{warnings:?}"
    );
}
