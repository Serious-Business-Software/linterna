//! A save larger than a frame has time for is made while the game plays on, and is never lost or half written.

use game::one_bit::OneBit;
use game::save::{SaveGame, Saves};
use game::{ConfigError, Game, Inputs, Screen, StateHasher, TickCtx, buttons};
use handheld::pretend::Pretend;
use handheld::{FileStore, Runner, keys};

/// Counts its ticks and carries a lot. A saves, B loads, the menu button empties the slot.
struct Carrier;

impl Game for Carrier {
    type Config = ();
    type State = (u32, Vec<u32>);
    const NAME: &'static str = "carrier";
    const TICK_RATE: u32 = 50;
    const SCREEN: Screen = Screen {
        size: [32, 8],
        ..Screen::LANDSCAPE
    };
    const ONE_BIT: Option<OneBit> = Some(OneBit::PATTERN);
    fn init(_: &(), _: u32) -> Result<Self::State, ConfigError> {
        Ok((0, (1_000_000..1_002_000).collect()))
    }
    fn tick(state: &mut Self::State, inputs: &Inputs, ctx: &mut TickCtx) {
        state.0 += 1;
        match inputs.players[0].buttons {
            buttons::ACTION => ctx.save_to(0),
            buttons::SECONDARY => ctx.load_from(0),
            buttons::START => ctx.delete_save(0),
            _ => {}
        }
    }
    fn hash(state: &Self::State, h: &mut StateHasher) {
        h.write(&state.0);
    }
}

impl SaveGame for Carrier {
    const SLOTS: &'static [&'static str] = &["one"];
}

fn runner() -> Runner<Carrier> {
    Runner::new((), 3).unwrap().with_saves()
}

/// One frame with `keys` held.
fn frame(runner: &mut Runner<Carrier>, device: &mut Pretend, keys: u8) {
    device.buttons.held = keys;
    runner.frame(device);
    device.clock += 20_000;
}

/// The count in the save, if there is one.
fn saved(device: &mut Pretend) -> Option<u32> {
    let saves = Saves::<Carrier, _>::new(FileStore::new(&mut device.folder));
    saves.load("one", 0).ok().map(|session| session.state().0)
}

#[test]
fn the_game_plays_on_while_it_is_made() {
    let (mut device, mut runner) = (Pretend::default(), runner());
    frame(&mut runner, &mut device, 0);
    frame(&mut runner, &mut device, keys::A);
    for count in 3..=5 {
        frame(&mut runner, &mut device, 0);
        assert_eq!(runner.session().state().0, count);
        assert!(device.folder.files.is_empty(), "{count}");
    }
    frame(&mut runner, &mut device, 0);
    assert_eq!(device.folder.files.len(), 1);
    assert_eq!(
        saved(&mut device),
        Some(2),
        "as it was when it was asked for"
    );
    assert!(device.log.is_empty(), "{:?}", device.log);
}

#[test]
fn being_put_away_finishes_it() {
    let (mut device, mut runner) = (Pretend::default(), runner());
    frame(&mut runner, &mut device, keys::A);
    assert_eq!(saved(&mut device), None);
    runner.suspend(&mut device);
    assert_eq!(saved(&mut device), Some(1));
}

#[test]
fn what_is_asked_next_finds_it_done() {
    let (mut device, mut runner) = (Pretend::default(), runner());
    frame(&mut runner, &mut device, keys::A);
    frame(&mut runner, &mut device, keys::B);
    assert_eq!(runner.session().state().0, 1, "loaded");
    frame(&mut runner, &mut device, keys::A);
    frame(&mut runner, &mut device, keys::MENU);
    for _ in 0..8 {
        frame(&mut runner, &mut device, 0);
    }
    assert_eq!(saved(&mut device), None, "it does not come back");
    // One in every frame is a slow way to play, and still each is whole.
    for count in 0..4 {
        frame(&mut runner, &mut device, keys::A);
        assert_eq!(saved(&mut device).is_some(), count > 0);
        frame(&mut runner, &mut device, 0);
        frame(&mut runner, &mut device, keys::A);
    }
    assert!(device.log.is_empty(), "{:?}", device.log);
}

#[test]
fn a_loss_of_power_leaves_the_save_before() {
    for frames in 0..6 {
        let (mut device, mut runner) = (Pretend::default(), runner());
        frame(&mut runner, &mut device, keys::A);
        for _ in 0..6 {
            frame(&mut runner, &mut device, 0);
        }
        frame(&mut runner, &mut device, keys::A);
        for _ in 0..frames {
            frame(&mut runner, &mut device, 0);
        }
        drop(runner);
        let whole = if frames < 4 { 1 } else { 8 };
        assert_eq!(saved(&mut device), Some(whole), "{frames}");
    }
}
