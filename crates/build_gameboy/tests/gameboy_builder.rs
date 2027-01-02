//! Conformance and full end-to-end Rust -> `.gb` ROM build + SM83 hardware emulation tests.

use build_gameboy::Gameboy;
use build_gameboy::emu::GameboyEmulator;
use build_gameboy::header::verify_header;
use builders::{Builder, GameInfo, Signing, conformance};
use gameboy::apu::TRIGGER_PULSE1;
use gameboy::{PaletteKind, keys};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(1);

fn temp_folder(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("linterna-gb-{label}-{pid}-{n}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn gameboy_builder_satisfies_platform_builders_conformance_kit() {
    let dir = temp_folder("conformance");
    let sample = conformance::sample_game(&dir).unwrap();
    let builder = Gameboy;
    assert_eq!(builder.platform(), "gameboy");
    conformance::check(&builder, &sample).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_gameboy_manifest_settings_are_reported_as_needs() {
    let dir = temp_folder("bad-settings");
    let sample = conformance::sample_game(&dir).unwrap();
    let manifest = sample.dir.join("Cargo.toml");
    let old = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(
        &manifest,
        format!("{old}\n[package.metadata.linterna]\ngameboy_cgb = \"super-fx\"\n"),
    )
    .unwrap();
    let reloaded = GameInfo::load(&dir, "coin_rush").unwrap();
    let release = reloaded.release(false).unwrap();
    let needs = Gameboy.needs(&reloaded, &release);
    assert!(
        needs.iter().any(|n| n.what.contains("gameboy_cgb")),
        "expected invalid gameboy_cgb need, got {needs:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pocket_coin_compiles_to_bootable_gb_cartridge_and_plays_on_sm83_hardware_emulator() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let game = GameInfo::load(repo_root, "pocket_coin").unwrap();
    let release = game.release(false).unwrap();
    let builder = Gameboy;
    assert_eq!(builder.needs(&game, &release), Vec::new());

    let out = temp_folder("pocket-coin-out");
    builder.prepare(&game, &release).unwrap();
    let artifacts = builder.build(&game, &release, &out).unwrap();
    assert_eq!(artifacts.len(), 1);
    assert_eq!(artifacts[0].kind, "gb");
    assert_eq!(artifacts[0].signing, Signing::NotNeeded);

    let rom_path = out.join(&artifacts[0].path);
    let rom = std::fs::read(&rom_path).unwrap();
    verify_header(&rom).expect("valid Nintendo DMG/MBC5 cartridge header and checksums");

    // Boot the generated `.gb` binary in the Sharp SM83 + DMG PPU/Joypad/APU hardware emulator!
    let mut emu = GameboyEmulator::from_rom(rom).unwrap();
    emu.run_game_frames(1, 16_000).unwrap();

    let boot_ppu = emu.snapshot_ppu();
    // HUD row 0 starts at col 1 with "COIN 00"
    assert_eq!(&boot_ppu.bg_map[1..8], b"COIN 00");
    // Three hardware OAM sprites visible (coin=0, hazard=1, player=2)
    let boot_visible: Vec<_> = boot_ppu.oam.iter().filter(|s| s.is_visible()).collect();
    assert_eq!(boot_visible.len(), 3);
    let start_player_x = boot_visible[2].x;

    // Hold RIGHT + A (dash right toward the initial coin at x = +24) across 6 game frames!
    let _ = emu.take_apu_triggers();
    emu.set_buttons(keys::RIGHT | keys::A);
    emu.run_game_frames(6, 6 * 450).unwrap();

    let after_ppu = emu.snapshot_ppu();
    let after_visible: Vec<_> = after_ppu.oam.iter().filter(|s| s.is_visible()).collect();
    assert_eq!(after_visible.len(), 3);
    assert!(
        after_visible[2].x > start_player_x,
        "player hardware OAM sprite X must advance rightward ({} -> {})",
        start_player_x,
        after_visible[2].x
    );
    // Player reached the coin at x=24 -> HUD BG tilemap updated to "COIN 01" and APU Pulse 1 sweep fired!
    assert_eq!(&after_ppu.bg_map[1..8], b"COIN 01");
    assert_ne!(
        emu.take_apu_triggers() & TRIGGER_PULSE1,
        0,
        "collecting coin on SM83 must trigger DMG APU Pulse 1 sweep register NR14"
    );

    // Live 160x144 DMG LCD RGBA screen renders non-uniform pixels
    let lcd = emu.render_rgba(PaletteKind::DmgGreen);
    assert_eq!(lcd.len(), 160 * 144 * 4);
    assert!(lcd.chunks_exact(4).any(|p| p != &lcd[0..4]));

    let _ = std::fs::remove_dir_all(&out);
}
