//! The whole game on the pretend device, through the one function a device's own crate calls.

use dropline::{Phase, SUB, runner, sounds};
use handheld::pretend::Pretend;
use handheld::{Buttons, CrankReading, keys};

fn device() -> Pretend {
    Pretend {
        crank: Some(CrankReading::default()),
        ..Pretend::default()
    }
}

#[test]
fn the_crank_lowers_the_hook() {
    let (mut runner, mut device) = (runner(5).unwrap(), device());
    assert_eq!(runner.refresh_rate(), 30);
    runner.frame(&mut device);
    device.buttons = Buttons {
        held: 0,
        pressed: keys::A,
    };
    for _ in 0..41 {
        device.clock += 33_333;
        runner.frame(&mut device);
        device.crank.as_mut().unwrap().angle += 1_800;
    }
    let state = runner.session().state();
    assert_eq!(state.phase, Phase::Fishing);
    assert!(
        (state.line / SUB - 130).abs() <= 1,
        "two turns: {}",
        state.line / SUB
    );
    assert!(device.log.is_empty(), "{:?}", device.log);
    assert!(device.shows_all_of(runner.picture()));
}

#[test]
fn putting_it_away_keeps_the_game() {
    let (mut first, mut device) = (runner(5).unwrap(), device());
    device.buttons.held = keys::A;
    first.frame(&mut device);
    device.buttons.held = 0;
    for _ in 0..30 {
        device.clock += 33_333;
        first.frame(&mut device);
    }
    first.suspend(&mut device);
    let left = first.session().state().left;
    assert!(left < 90 * 30 - 25);
    // Another day, the title's B goes on with it.
    let mut again = runner(6).unwrap();
    device.buttons.held = keys::B;
    again.frame(&mut device);
    assert_eq!(again.session().state().phase, Phase::Fishing);
    assert_eq!(again.session().state().left, left);
    assert!(device.log.is_empty(), "{:?}", device.log);
}

#[test]
fn every_sound_is_carried() {
    let bank = sounds().unwrap();
    assert!(bank.lacks().is_empty(), "{:?}", bank.lacks());
    assert!(bank.bytes() < 20_000, "{}", bank.bytes());
    let (mut runner, mut device) = (runner(5).unwrap(), device());
    let mut tap = runner.tap().unwrap();
    device.buttons.held = keys::A;
    let (mut left, mut right) = ([0; 1_470], [0; 1_470]);
    let mut loud = 0;
    for _ in 0..60 {
        runner.frame(&mut device);
        device.clock += 33_333;
        device.crank.as_mut().unwrap().angle += 1_800;
        tap.fill(&mut left, &mut right);
        loud += u32::from(left.iter().any(|sample| sample.abs() > 1_000));
    }
    assert!(loud > 20, "the reel clicks: {loud}");
}
