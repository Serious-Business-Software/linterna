//! Headless deterministic gameplay and Game Boy PPU projection tests for Pocket Coin.

use gameboy::prelude::*;
use gameboy::pretend::Pretend;
use pocket_coin::{Config, PocketCoin};

#[test]
fn identical_inputs_produce_identical_hashes_and_player_collects_coin() {
    let mut right = Inputs::default();
    right.players[0].axis = [1, 0];

    let run = || {
        let mut session = Session::<PocketCoin>::new(Config::default(), 11, 60).unwrap();
        let start_x = session.state().player_x;
        for _ in 0..12 {
            session.step(&right);
        }
        assert!(session.state().player_x > start_x);
        // Initial coin sits at (24, 0); moving right reaches it and scores.
        assert!(session.state().coins >= 1);
        session.hash()
    };
    assert_eq!(run(), run());
}

#[test]
fn gameboy_runner_projects_player_coin_hazard_and_hud_on_160x144_dmg_screen() {
    let mut runner = pocket_coin::runner(5).unwrap();
    let mut device = Pretend {
        buttons: Buttons {
            held: keys::RIGHT,
            pressed: keys::A,
        },
        ..Pretend::default()
    };
    runner.frame(&mut device);

    let visible: Vec<_> = device.ppu.oam.iter().filter(|s| s.is_visible()).collect();
    assert!(
        visible.len() >= 3,
        "player, coin, and hazard should appear as hardware OAM sprites"
    );
    let rgba = device.rgba(PaletteKind::DmgGreen);
    assert_eq!(rgba.len(), 160 * 144 * 4);
}

#[test]
fn start_saves_once_while_it_is_held_and_select_brings_the_save_back() {
    let mut runner = pocket_coin::runner(5).unwrap();
    let mut device = Pretend::default();
    let mut play = |held: u8, frames: u32| {
        for _ in 0..frames {
            device.buttons = Buttons { held, pressed: 0 };
            runner.frame(&mut device);
            device.advance_micros(16_667);
        }
        runner.session().state().player_x
    };
    let saved = play(keys::LEFT, 3);
    assert_eq!(play(keys::START | keys::LEFT, 3), saved - 6);
    play(0, 1);
    assert_eq!(
        play(keys::SELECT, 2),
        saved - 2,
        "the save of the first tick with START"
    );
}
