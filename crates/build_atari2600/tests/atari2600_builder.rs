//! Conformance, settings/fit diagnostics, and full end-to-end Rust `star_vault` -> `.a26` ROM
//! compilation and cycle-accurate 6507 + TIA hardware execution tests.

mod support;

use atari2600::keys;
use build_atari2600::emulator::Console;
use build_atari2600::{Atari2600, Settings, Tools};
use builders::{Builder, GameInfo, Need, Signing, conformance};
use std::path::Path;
use support::{folder, sample_no_std_game};

#[test]
fn builder_satisfies_conformance_contract() {
    let builder = Atari2600::default();
    assert_eq!(builder.platform(), "atari2600");
    let game = sample_no_std_game("", true);
    conformance::check(&builder, &game).unwrap();
}

#[test]
fn needs_and_prepare_report_missing_target_bad_settings_and_std_only_games() {
    let game = sample_no_std_game("", true);
    let release = game.release(false).unwrap();
    let missing_target = Atari2600::with_tools(Tools {
        toolchain: |_| {
            vec![Need::new(
                "Rust's wasm32-unknown-unknown target",
                "Run rustup.",
            )]
        },
    });
    let needs = missing_target.needs(&game, &release);
    assert_eq!(needs.len(), 1);
    assert!(needs[0].what.contains("wasm32-unknown-unknown"));

    let bad_tv = sample_no_std_game("atari2600_tv = \"secam\"", true);
    let tv_needs = Atari2600::default().needs(&bad_tv, &release);
    assert_eq!(tv_needs.len(), 1);
    assert!(tv_needs[0].what.contains("atari2600_tv"), "{tv_needs:?}");

    let std_game = sample_no_std_game("", false);
    let err = Atari2600::default()
        .prepare(&std_game, &release)
        .unwrap_err()
        .to_string();
    assert!(err.contains("no_std"), "{err}");

    let settings = Settings::of(&sample_no_std_game(
        "atari2600_game = \"Vault\"\natari2600_features = [\"small\"]\natari2600_tv = \"ntsc\"",
        true,
    ))
    .unwrap();
    assert_eq!(settings.game_type, "Vault");
    assert_eq!(settings.features, ["small"]);
    assert_eq!(settings.tv, "ntsc");
}

#[test]
fn star_vault_compiles_to_a26_rom_and_plays_on_6507_tia_emulator() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let game = GameInfo::load(root, "star_vault").unwrap();
    let release = game.release(false).unwrap();
    let builder = Atari2600::default();
    assert_eq!(builder.needs(&game, &release), []);
    builder.prepare(&game, &release).unwrap();

    let out = folder("star-vault-out");
    let artifacts = builder.build(&game, &release, &out).unwrap();
    assert_eq!(artifacts.len(), 1);
    let expected_name = format!("StarVault-{}-{}.a26", release.version, release.build);
    assert_eq!(artifacts[0].path.to_str(), Some(expected_name.as_str()));
    assert_eq!(artifacts[0].kind, "a26");
    assert_eq!(artifacts[0].signing, Signing::NotNeeded);

    let rom_bytes = std::fs::read(out.join(&artifacts[0].path)).unwrap();
    assert!(rom_bytes.len() >= 8192 && rom_bytes.len().is_multiple_of(2048));

    // Boot the compiled Rust `.a26` cartridge from the 6507 hardware reset vector!
    let mut console = Console::new(&rom_bytes).unwrap();
    let title_frame = console.run_frame(0).unwrap();
    assert_eq!(title_frame.scanlines, 262);
    assert!(
        title_frame.p0_active_lines > 0,
        "expected courier ship on TIA Player 0"
    );
    assert!(
        title_frame.p1_active_lines > 0,
        "expected security drone on TIA Player 1"
    );
    assert!(
        title_frame.pf_lit_pixels > 100,
        "expected vault walls & HUD digits on TIA Playfield"
    );
    let initial_p0_x = title_frame.p0_x;

    // Step 1: Pulse Console GAME RESET (`SWCHB` bit 0) + Left Difficulty A (`SWCHB` bit 6) on
    // Frame 0 so Step 1 starts play and triggers TIA polynomial audio (`"coin"`), while holding
    // `RIGHT` (`SWCHA`) + `FIRE` (`INPT4`) across the remaining frames so Step 2 immediately
    // latches joystick movement and a fresh `FIRE` press!
    let mut start_audv = [0_u8; 2];
    for frame_idx in 0..15_000 {
        let pad = if frame_idx == 0 {
            keys::RESET | keys::LEFT_DIFF_A
        } else {
            keys::RIGHT | keys::FIRE | keys::LEFT_DIFF_A
        };
        let f = console.run_frame(pad).unwrap();
        assert_eq!(f.scanlines, 262);
        if f.audio[0].audv > 0 || f.audio[1].audv > 0 {
            start_audv = [f.audio[0].audv, f.audio[1].audv];
            break;
        }
    }
    assert!(
        start_audv[0] > 0 || start_audv[1] > 0,
        "expected TIA polynomial audio when starting Star Vault"
    );

    // Step 2 is now running with `RIGHT | FIRE | LEFT_DIFF_A`: verify TIA audio envelope updates,
    // TIA Player 0 moves right, and TIA Missile 0 lights up with the fired plasma bolt!
    let mut moved_frame = title_frame;
    let mut saw_missile0 = false;
    for _ in 0..15_000 {
        moved_frame = console
            .run_frame(keys::RIGHT | keys::FIRE | keys::LEFT_DIFF_A)
            .unwrap();
        assert_eq!(moved_frame.scanlines, 262);
        if moved_frame.m0_active_lines > 0 {
            saw_missile0 = true;
            break;
        }
    }
    assert!(
        moved_frame.p0_x > initial_p0_x,
        "expected compiled Rust tick/draw to move TIA Player 0 right (was {initial_p0_x}, now {})",
        moved_frame.p0_x
    );
    assert!(saw_missile0, "expected plasma bolt on TIA Missile 0");
    assert!(
        moved_frame.audio[0].audv > 0 && moved_frame.audio[1].audv > 0,
        "expected both 2-channel TIA audio voices active (decaying coin + fresh laser fire): {:?}",
        moved_frame.audio
    );
}
