//! Builder conformance, `[package.metadata.linterna]` settings, `#![no_std]` fit checks, and full end-to-end
//! `astro_disc` `.rom` build + CP1610 hardware emulator execution test.

use build_intellivision::{Intellivision, Settings};
use builders::{Builder, GameInfo, Signing, conformance};
use intellivision::controller::{ActionButtons, Controller, DiscDir};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

fn temp_folder(label: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("build-intellivision-{label}-{pid}-{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::canonicalize(&dir).unwrap()
}

fn write_file(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn sample_intellivision_game(extra_settings: &str) -> GameInfo {
    let root = temp_folder("sample");
    conformance::sample_game(&root).unwrap();
    let head = |name: &str| {
        format!("[package]\nname = {name:?}\nversion = \"1.0.0\"\nedition = \"2024\"\n")
    };
    write_file(
        &root,
        "crates/intellivision/Cargo.toml",
        &head("intellivision"),
    );
    write_file(&root, "crates/intellivision/src/lib.rs", "#![no_std]\n");
    let manifest = head("coin_rush")
        + "[dependencies]\nintellivision = { path = \"../intellivision\" }\n"
        + "[package.metadata.linterna]\n"
        + extra_settings;
    write_file(&root, "crates/coin_rush/Cargo.toml", &manifest);
    write_file(&root, "crates/coin_rush/src/lib.rs", "#![no_std]\n");
    let status = Command::new(env!("CARGO"))
        .current_dir(&root)
        .args(["generate-lockfile", "--offline"])
        .output()
        .unwrap()
        .status;
    assert!(status.success());
    GameInfo::load(&root, "coin_rush").unwrap()
}

#[test]
fn intellivision_builder_passes_conformance_contract() {
    let builder = Intellivision::default();
    assert_eq!(builder.platform(), "intellivision");
    let sample = sample_intellivision_game("");
    conformance::check(&builder, &sample).unwrap();
    let _ = fs::remove_dir_all(&sample.root);
}

#[test]
fn settings_parse_defaults_overrides_and_reject_invalid_values() {
    let sample = sample_intellivision_game("");
    let defaults = Settings::of(&sample).unwrap();
    assert_eq!(defaults.title, "COIN RUSH");
    assert_eq!(defaults.year, 2026);
    assert_eq!(defaults.game_type, "CoinRush");
    assert!(defaults.features.is_empty());
    let _ = fs::remove_dir_all(&sample.root);

    let custom_game = sample_intellivision_game(
        "intellivision_title = \"STAR DISC\"\nintellivision_year = 1982\n\
         intellivision_game = \"play::StarDisc\"\nintellivision_features = [\"arcade\"]\n\
         [features]\narcade = []\n",
    );
    let custom = Settings::of(&custom_game).unwrap();
    assert_eq!(custom.title, "STAR DISC");
    assert_eq!(custom.year, 1982);
    assert_eq!(custom.game_type, "play::StarDisc");
    assert_eq!(custom.features, ["arcade"]);
    let _ = fs::remove_dir_all(&custom_game.root);

    for (bad, needle) in [
        ("intellivision_title = \"\"", "intellivision_title"),
        ("intellivision_year = 1800", "intellivision_year"),
        ("intellivision_game = \"bad name\"", "intellivision_game"),
        ("intellivision_features = 7", "intellivision_features"),
    ] {
        let g = sample_intellivision_game(bad);
        let err = Settings::of(&g).unwrap_err().to_string();
        assert!(err.contains(needle), "{bad} -> {err}");
        let _ = fs::remove_dir_all(&g.root);
    }
}

#[test]
fn fit_rejects_games_requiring_std() {
    let g = sample_intellivision_game("");
    write_file(
        &g.root,
        "crates/coin_rush/src/lib.rs",
        "// missing no_std\n",
    );
    let release = g.release(false).unwrap();
    let builder = Intellivision::default();
    let needs = builder.needs(&g, &release);
    assert!(
        needs.iter().any(|n| n.what.contains("standard library")),
        "{needs:?}"
    );
    assert!(builder.prepare(&g, &release).is_err());
    let _ = fs::remove_dir_all(&g.root);
}

#[test]
fn builds_astro_disc_cartridge_and_executes_compiled_rust_game_on_cp1610_emulator() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let game = GameInfo::load(repo_root, "astro_disc").unwrap();
    let release = game.release(false).unwrap();
    let builder = Intellivision::default();
    assert_eq!(builder.needs(&game, &release), Vec::new());
    builder.prepare(&game, &release).unwrap();

    let out = temp_folder("astro-out");
    let artifacts = builder.build(&game, &release, &out).unwrap();
    assert_eq!(artifacts.len(), 3);
    for art in &artifacts {
        assert_eq!(art.signing, Signing::NotNeeded);
        assert!(
            out.join(&art.path).is_file(),
            "missing {}",
            art.path.display()
        );
    }

    let rom_art = artifacts.iter().find(|a| a.kind == "rom").unwrap();
    let rom_bytes = fs::read(out.join(&rom_art.path)).unwrap();
    // Validate Intellicart .rom header & all CRC-16 checksums.
    let decoded = build_intellivision::rom::RomImage::decode_icart(&rom_bytes).unwrap();
    assert!(!decoded.segments().is_empty());

    // Boot the compiled .rom inside the General Instrument CP1610 + STIC + PSG hardware emulator!
    let mut emu = build_intellivision::emu::Emulator::from_rom_bytes(&rom_bytes).unwrap();

    // Run initial boot frames until the first VBlank handshake enables the STIC display.
    for _ in 0..8 {
        emu.step_frame();
        if emu.display_enabled() {
            break;
        }
    }
    assert!(
        emu.display_enabled(),
        "VBlank ISR must write $0020 STIC display handshake"
    );

    // Verify BACKTAB HUD shows GROM ASCII "SC00000" at top-left ($0200..=$0206).
    let b0 = emu.read_word(0x0200);
    let b1 = emu.read_word(0x0201);
    assert_eq!((b0 >> 3) & 0xFF, u16::from(b'S' - b' '));
    assert_eq!((b1 >> 3) & 0xFF, u16::from(b'C' - b' '));
    assert_eq!(read_backtab_score(&emu), 0);

    // Press Top Action button on Player 1 ($01FF) to start play and trigger "start" PSG tone!
    let press_action = Controller {
        disc: None,
        actions: ActionButtons::TOP,
        keypad: None,
    };
    emu.set_controller_port(0, press_action.encode_port());
    let mut heard_psg = false;
    for _ in 0..6 {
        emu.step_frame();
        if emu.psg().channel_volume(0) > 0 && emu.psg().tone_enabled(0) {
            heard_psg = true;
        }
    }
    assert!(
        heard_psg,
        "starting game must drive AY-3-8914 PSG tone channel"
    );

    // Record initial player ship hardware MOB 0 X & Y registers ($0000 and $0008).
    let initial_mob_x = emu.stic_reg(0x0000) & 0x00FF;
    let initial_mob_y = emu.stic_reg(0x0008) & 0x007F;
    assert_ne!(
        emu.stic_reg(0x0000) & 0x0200,
        0,
        "player ship MOB 0 must be visible"
    );

    // Inject Mattel Disc South-East + Top Action button on $01FF across several frames:
    // verify player ship MOB moves East (+X) and South (+Y) and firing drives PSG!
    let steer_and_fire = Controller {
        disc: Some(DiscDir::SE),
        actions: ActionButtons::TOP,
        keypad: None,
    };
    emu.set_controller_port(0, steer_and_fire.encode_port());
    for _ in 0..10 {
        emu.step_frame();
    }
    let moved_mob_x = emu.stic_reg(0x0000) & 0x00FF;
    let moved_mob_y = emu.stic_reg(0x0008) & 0x007F;
    assert!(
        moved_mob_x > initial_mob_x,
        "expected MOB 0 X to move right from {initial_mob_x}, got {moved_mob_x}"
    );
    assert!(
        moved_mob_y > initial_mob_y,
        "expected MOB 0 Y to move down from {initial_mob_y}, got {moved_mob_y}"
    );

    // Steer the 16-way Disc toward live hardware MOB 1 (energy core) and fire until BACKTAB score digits update!
    for _ in 0..48 {
        if read_backtab_score(&emu) > 0 {
            break;
        }
        let ship_x = i32::from(emu.stic_reg(0x0000) & 0x00FF);
        let ship_y = i32::from(emu.stic_reg(0x0008) & 0x007F);
        let core_x = i32::from(emu.stic_reg(0x0001) & 0x00FF);
        let core_y = i32::from(emu.stic_reg(0x0009) & 0x007F);
        let dx = core_x - ship_x;
        let dy = core_y - ship_y;
        let dir = match (dx.signum(), dy.signum()) {
            (1, 1) => Some(DiscDir::SE),
            (1, -1) => Some(DiscDir::NE),
            (-1, 1) => Some(DiscDir::SW),
            (-1, -1) => Some(DiscDir::NW),
            (1, 0) => Some(DiscDir::E),
            (-1, 0) => Some(DiscDir::W),
            (0, 1) => Some(DiscDir::S),
            (0, -1) => Some(DiscDir::N),
            _ => None,
        };
        let pad = Controller {
            disc: dir,
            actions: ActionButtons::TOP,
            keypad: None,
        };
        emu.set_controller_port(0, pad.encode_port());
        emu.step_frame();
    }
    assert!(
        read_backtab_score(&emu) >= 10,
        "collecting a core or blasting a drone must update BACKTAB GROM score digits ($0202..=$0206), got {}",
        read_backtab_score(&emu)
    );

    // Render full 160x96 RGBA frame directly from the emulator's live STIC + GRAM + BACKTAB state!
    let rgba = emu.render_rgba();
    assert_eq!(rgba.len(), 160 * 96 * 4);

    let _ = fs::remove_dir_all(&out);
}

fn read_backtab_score(emu: &build_intellivision::emu::Emulator) -> u32 {
    let mut score = 0u32;
    for col in 2..7u16 {
        let grom_card = ((emu.read_word(0x0200 + col) >> 3) & 0x00FF) as u8;
        let digit = grom_card.saturating_sub(b'0' - b' ');
        assert!(
            digit <= 9,
            "expected GROM ASCII digit in BACKTAB col {col}, got card {grom_card}"
        );
        score = score * 10 + u32::from(digit);
    }
    score
}
