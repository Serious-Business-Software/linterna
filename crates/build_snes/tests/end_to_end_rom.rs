//! End-to-end TDD integration test: builds `star_knight` into a `.sfc` LoROM cartridge and runs it on 65C816 hardware!

use build_snes::emulator::SnesEmulator;
use build_snes::{LoRomHeader, Snes};
use builders::{Builder, GameInfo, Signing};
use snes::ppu::unpack_oam_entry;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT_OUT: AtomicU32 = AtomicU32::new(0);

fn temp_out(tag: &str) -> PathBuf {
    let n = NEXT_OUT.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("build-snes-rom-{tag}-{pid}-{n}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn builds_star_knight_sfc_cartridge_and_plays_compiled_rust_game_on_65c816_emulator() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let game = GameInfo::load(root, "star_knight").unwrap();
    let release = game.release(false).unwrap();
    let builder = Snes::default();

    assert!(
        builder.needs(&game, &release).is_empty(),
        "machine has wasm32-unknown-unknown and star_knight fits #![no_std]"
    );
    builder.prepare(&game, &release).unwrap();

    let out = temp_out("star-knight");
    let artifacts = builder.build(&game, &release, &out).unwrap();
    assert_eq!(artifacts.len(), 1);
    let expected_name = format!("StarKnight-{}-{}.sfc", release.version, release.build);
    assert_eq!(artifacts[0].path, PathBuf::from(&expected_name));
    assert_eq!(artifacts[0].kind, "sfc");
    assert_eq!(artifacts[0].signing, Signing::NotNeeded);

    let rom_path = out.join(&artifacts[0].path);
    let rom = std::fs::read(&rom_path).expect("built .sfc cartridge exists");
    let _ = std::fs::remove_dir_all(&out);

    // 1. Verify LoROM cartridge size and internal header checksum.
    assert!(rom.len() >= 256 * 1024 && rom.len().is_power_of_two());
    let header = LoRomHeader::read(&rom).unwrap();
    assert_eq!(&header.title, b"STAR KNIGHT          ");
    assert_eq!(header.map_mode, 0x30);
    assert_eq!(header.cartridge_type, 0x02);
    assert_eq!(header.checksum ^ header.complement, 0xFFFF);
    let byte_sum = rom
        .iter()
        .map(|&b| u16::from(b))
        .fold(0u16, u16::wrapping_add);
    assert_eq!(header.checksum, byte_sum);

    // 2. Boot the compiled Rust `.sfc` cartridge in the 65C816 + S-PPU + DMA + SPC700 hardware emulator!
    let mut emu = SnesEmulator::new(rom);
    emu.boot()
        .expect("Star Knight .sfc boots cleanly on 65C816");
    assert!(!emu.cpu().emulation_mode());
    assert!(emu.apu().driver_running());
    assert_eq!(emu.ppu().bg_mode(), 0x09);
    assert_eq!(emu.ppu().tm(), 0x15);
    assert_eq!(emu.ppu().inidisp(), 0x0F);

    // Capture initial player ship OAM sprite position & BG3 HUD score tiles at VRAM $3800.
    let ship0 = unpack_oam_entry(emu.ppu().oam(), 0);
    assert!(
        ship0.y < 224 && ship0.large,
        "16x16 Star Knight ship visible in hardware OAM"
    );
    let hud_initial: Vec<u16> = (0..32)
        .map(|col| emu.ppu().vram_word(0x3800 + 32 + col))
        .collect();
    assert!(
        hud_initial
            .iter()
            .any(|&w| (w & 0x2000) != 0 && (w & 0x03FF) != 0),
        "BG3 HUD score row uploaded to S-PPU VRAM $3820"
    );

    // 3. Inject SNES joypad 1 buttons (`RIGHT | A`) across 10 frames so the ship flies right, fires a plasma bolt,
    // destroys the downrange comet, increments score (`00000` -> `00100`), updates BG3 VRAM, and triggers SPC700 audio!
    let pad_right_a = snes::keys::RIGHT | snes::keys::A;
    for frame in 0..10 {
        let pad = if frame == 0 {
            pad_right_a
        } else {
            snes::keys::RIGHT
        };
        emu.step_frame(pad, 0).expect("65C816 frame step succeeds");
    }

    let ship_after = unpack_oam_entry(emu.ppu().oam(), 0);
    assert!(
        ship_after.x > ship0.x,
        "injected $4218 RIGHT joypad moved hardware OAM ship X ({} -> {})",
        ship0.x,
        ship_after.x
    );

    let hud_after: Vec<u16> = (0..32)
        .map(|col| emu.ppu().vram_word(0x3800 + 32 + col))
        .collect();
    assert_ne!(
        hud_after, hud_initial,
        "comet destruction updated BG3 HUD score tiles in S-PPU VRAM via VBlank DMA"
    );

    assert!(
        emu.apu().commands_played().len() >= 2,
        "SPC700 driver played both laser and comet-hit BRR synth commands"
    );

    // 4. Render hardware S-PPU VRAM + CGRAM + OAM to 256x224 RGBA and confirm multi-layer output.
    let rgba = emu.render_rgba();
    assert_eq!(rgba.len(), 256 * 224 * 4);
    let lit = rgba
        .chunks_exact(4)
        .filter(|px| px[0] > 80 || px[1] > 80 || px[2] > 80)
        .count();
    assert!(
        lit > 200,
        "hardware S-PPU Mode 1 renders lit sprites, BG1 bands, and BG3 HUD"
    );
}
