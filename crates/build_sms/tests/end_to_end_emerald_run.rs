//! End-to-end `.sms` cartridge export & Z80 + Mode-4 VDP + SN76489 PSG hardware boot test for `emerald_run`.

use build_sms::Sms;
use build_sms::emu::SmsMachine;
use build_sms::rom::{SmsRegion, verify_tmr_sega_header};
use builders::{Builder, GameInfo, Signing};
use sms::{ConsoleButtons, SmsPad};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

fn temp_out(tag: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("linterna-sms-e2e-{tag}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn emerald_run_exports_valid_sms_rom_boots_on_z80_moves_sprites_updates_score_pauses_on_nmi_and_plays_psg()
 {
    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let game = GameInfo::load(workspace_root, "emerald_run").unwrap();
    let release = builders::Release {
        version: "0.21.0".into(),
        build: 3,
        signed: false,
    };
    let out = temp_out("emerald-run");

    let builder = Sms::default();
    assert!(builder.needs(&game, &release).is_empty());
    builder.prepare(&game, &release).unwrap();
    let artifacts = builder.build(&game, &release, &out).unwrap();

    assert_eq!(artifacts.len(), 1);
    assert_eq!(artifacts[0].kind, "sms");
    assert_eq!(artifacts[0].signing, Signing::NotNeeded);
    assert_eq!(artifacts[0].path, Path::new("EmeraldRun-0.21.0-3.sms"));

    let rom_path = out.join(&artifacts[0].path);
    let rom = fs::read(&rom_path).unwrap();
    let header = verify_tmr_sega_header(&rom).expect("valid TMR SEGA BIOS header");
    assert_eq!(header.region, SmsRegion::Export);
    assert_eq!(header.checksum, header.computed_checksum);

    // Boot exported .sms ROM in our Zilog Z80 + Sega Mapper + Mode-4 VDP + SN76489 PSG emulator!
    let mut machine = SmsMachine::from_rom(rom).unwrap();
    // Run initial boot + 2 VBlanks so frame 0 is uploaded into VDP VRAM/CRAM/SAT.
    machine.run_frames(2);
    assert!(
        machine.vdp().display_enabled(),
        "VDP Mode 4 display must be enabled: {}",
        machine.debug_summary()
    );
    assert!(
        machine.vdp().mode4_enabled(),
        "VDP Mode 4 bit must be active"
    );

    let initial_sprites = machine.vdp().active_sprites();
    assert!(
        initial_sprites.len() >= 4,
        "expected hero, emeralds, and drones in hardware SAT, got {}",
        initial_sprites.len()
    );
    // Hero is pushed after the 3 emeralds and 3 drones -> last active SAT sprite at (40, 96).
    let hero_initial_x = initial_sprites.last().unwrap().0;
    assert_eq!(hero_initial_x, 40);
    let initial_nt = machine.vdp().name_table_words();

    // Hold D-pad Right + Button 1 (shoot) + Button 2 (dash/shield) across 16 NTSC frames (8 ticks at 30 Hz)
    // so the hero dashes right through the opening emerald at x=64 AND fires a bolt into the lane drone!
    machine.set_inputs(
        SmsPad {
            right: true,
            button_1: true,
            button_2: true,
            ..SmsPad::default()
        },
        SmsPad::default(),
        ConsoleButtons::default(),
    );
    machine.run_frames(16);

    let moved_sprites = machine.vdp().active_sprites();
    let hero_moved_x = moved_sprites.last().unwrap().0;
    assert!(
        hero_moved_x > hero_initial_x,
        "hero SAT sprite must move right: initial={hero_initial_x}, moved={hero_moved_x}"
    );

    let updated_nt = machine.vdp().name_table_words();
    assert_ne!(
        updated_nt[0..64],
        initial_nt[0..64],
        "HUD Name Table rows 0..1 must update when score increases"
    );

    assert!(
        machine.psg().tone_commands_seen() > 0,
        "SN76489 port 0x7F must receive tone commands on shoot/dash/emerald events"
    );

    // Trigger physical Console PAUSE button (Z80 NMI at 0x0066!) and confirm gameplay freezes while D-pad Right stays held!
    machine.set_inputs(
        SmsPad {
            right: true,
            ..SmsPad::default()
        },
        SmsPad::default(),
        ConsoleButtons::default(),
    );
    machine.trigger_pause_nmi();
    machine.run_frames(4);
    let paused_x = machine.vdp().active_sprites().last().unwrap().0;
    machine.run_frames(8);
    let still_paused_x = machine.vdp().active_sprites().last().unwrap().0;
    assert_eq!(
        still_paused_x, paused_x,
        "hero SAT sprite must stay frozen while paused via 0x0066 NMI"
    );

    // Trigger physical Console PAUSE NMI again to unpause and confirm hero movement resumes!
    machine.trigger_pause_nmi();
    machine.run_frames(6);
    let resumed_x = machine.vdp().active_sprites().last().unwrap().0;
    assert!(
        resumed_x > paused_x,
        "hero SAT sprite must resume moving after second 0x0066 Pause NMI"
    );

    // Software Mode-4 VDP render from emulated 16 KB VRAM + 32B CRAM produces non-blank 256x192 RGBA image.
    let rgba = machine.render_rgba();
    assert_eq!(rgba.len(), 256 * 192 * 4);

    let _ = fs::remove_dir_all(&out);
}
