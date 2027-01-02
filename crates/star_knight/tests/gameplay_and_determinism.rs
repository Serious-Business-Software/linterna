//! TDD tests for `star_knight`: deterministic replays, PNG sprite atlas integrity, gameplay rules, and SNES projection.

use snes::ppu::unpack_oam_entry;
use snes::prelude::*;
use snes::pretend::Pretend;
use star_knight::{Config, StarKnight, runner, sprites};

#[test]
fn embedded_sprite_atlas_is_valid_png_for_both_desktop_and_snes() {
    let decoder = png::Decoder::new(sprites::ATLAS_PNG);
    let mut reader = decoder.read_info().expect("valid PNG header and CRC");
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .expect("valid PNG IDAT and Adler32");
    assert_eq!((info.width, info.height), (64, 16));
    assert_eq!(sprites::KNIGHT.size(0), [16, 16]);
    assert_eq!(sprites::COMET.size(0), [16, 16]);
    assert_eq!(sprites::BOLT.size(0), [8, 8]);
}

#[test]
fn identical_inputs_produce_identical_state_hashes_across_sessions() {
    let run_once = || {
        let mut session = Session::<StarKnight>::new(Config::default(), 42, 32).unwrap();
        for tick in 0..40u32 {
            let mut inputs = Inputs::default();
            inputs.players[0].axis = [1, if tick < 10 { 1 } else { -1 }];
            if tick % 8 == 0 {
                inputs.players[0].buttons = buttons::ACTION;
            }
            if tick == 15 {
                inputs.players[0].buttons |= buttons::SECONDARY;
            }
            session.step(&inputs);
        }
        (session.hash(), session.state().clone())
    };
    let (h1, s1) = run_once();
    let (h2, s2) = run_once();
    assert_eq!(h1, h2);
    assert_eq!(s1, s2);
    assert!(
        s1.score >= 100,
        "fired bolt destroyed target comet and scored"
    );
}

#[test]
fn snes_runner_projects_star_knight_oam_sprites_bg3_hud_and_spc700_audio() {
    let mut device = Pretend::default();
    let mut game_runner = runner(99).unwrap();

    // Frame 0: initial boot draw.
    game_runner.frame(&mut device);
    let initial_ship = unpack_oam_entry(device.display.oam_bytes(), 0);
    assert!(initial_ship.y < 224, "player ship is visible in OAM");
    let initial_bg3_zero = device.display.bg3_entry(10, 1);
    assert_ne!(
        initial_bg3_zero & 0x2000,
        0,
        "HUD score digit sits on BG3 priority layer"
    );

    // Frame 1..12: Hold Right + tap A to move ship right, fire bolt, hit lane comet, and score!
    for f in 1..=12u64 {
        device.clock = f * 16_667;
        device.pads[0].held = snes::keys::RIGHT;
        if f == 1 {
            device.pads[0].pressed = snes::keys::A;
        }
        game_runner.frame(&mut device);
    }

    let moved_ship = unpack_oam_entry(device.display.oam_bytes(), 0);
    assert!(
        moved_ship.x > initial_ship.x,
        "ship OAM X moved right ({} -> {})",
        initial_ship.x,
        moved_ship.x
    );
    assert!(
        game_runner.session().state().score >= 100,
        "lane comet hit incremented score"
    );
    assert!(
        device.audio.len() >= 2,
        "emitted SPC700 audio commands for laser and comet hit"
    );

    let rgba = device.rgba();
    assert_eq!(rgba.len(), 256 * 224 * 4);
    let bright_pixels = rgba
        .chunks_exact(4)
        .filter(|px| px[0] > 100 || px[1] > 100 || px[2] > 100)
        .count();
    assert!(
        bright_pixels > 200,
        "rendered Mode 1 RGBA scene has rich visible art"
    );
}
