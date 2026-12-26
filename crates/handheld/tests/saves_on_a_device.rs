//! Saves on the pretend device: the engine's own files, whole or not at all.

use game::one_bit::OneBit;
use game::save::{MemoryStore, SaveGame, SaveStore, Saves};
use game::session::Session;
use game::{ConfigError, Game, Inputs, Screen, StateHasher, TickCtx, buttons};
use handheld::pretend::Pretend;
use handheld::{FileStore, Runner, keys};

/// Counts its ticks. A saves to `one`, B loads it, the menu button empties it, left names a slot there is not, and
/// being put away saves to `away`.
struct Counter;

impl Game for Counter {
    type Config = ();
    type State = u32;
    const NAME: &'static str = "counter";
    const TICK_RATE: u32 = 50;
    const SCREEN: Screen = Screen {
        size: [32, 8],
        ..Screen::LANDSCAPE
    };
    const ONE_BIT: Option<OneBit> = Some(OneBit::PATTERN);
    fn init(_: &(), _: u32) -> Result<u32, ConfigError> {
        Ok(0)
    }
    fn tick(count: &mut u32, inputs: &Inputs, ctx: &mut TickCtx) {
        *count += 1;
        let player = inputs.players[0];
        match player.buttons {
            buttons::ACTION => ctx.save_to(0),
            buttons::SECONDARY => ctx.load_from(0),
            buttons::START => ctx.delete_save(0),
            buttons::BACKGROUNDED => ctx.save_to(1),
            _ if player.axis[0] < 0 => ctx.save_to(9),
            _ => {}
        }
    }
    fn hash(count: &u32, h: &mut StateHasher) {
        h.write(count);
    }
}

impl SaveGame for Counter {
    const SLOTS: &'static [&'static str] = &["one", "away"];
}

fn runner() -> Runner<Counter> {
    Runner::new((), 3).unwrap().with_saves()
}

/// One frame with `keys` held.
fn frame(runner: &mut Runner<Counter>, device: &mut Pretend, keys: u8) {
    device.buttons.held = keys;
    runner.frame(device);
    device.clock += 20_000;
    device.buttons.held = 0;
}

fn count(runner: &Runner<Counter>) -> u32 {
    *runner.session().state()
}

#[test]
fn a_save_loads_into_the_next_run() {
    let mut device = Pretend {
        date: 1_798_000_000_000,
        ..Pretend::default()
    };
    let mut first = runner();
    for keys in [0, 0, keys::A, 0, 0] {
        frame(&mut first, &mut device, keys);
    }
    assert_eq!(count(&first), 5);
    let files: Vec<_> = device.folder.files.keys().cloned().collect();
    assert_eq!(files, ["save-one.json"]);
    let mut again = runner();
    frame(&mut again, &mut device, keys::B);
    assert_eq!((count(&again), again.session().tick_index()), (3, 3));
    frame(&mut again, &mut device, 0);
    assert_eq!(count(&again), 4, "and plays on");
    assert!(again.session().recorded_inputs().is_empty());
    assert!(device.log.is_empty(), "{:?}", device.log);
    let info = Saves::<Counter, _>::new(FileStore::new(&mut device.folder)).info("one");
    assert_eq!(info.unwrap().saved_at_ms, 1_798_000_000_000);
    frame(&mut again, &mut device, keys::MENU);
    assert!(device.folder.files.is_empty());
}

#[test]
fn the_file_is_the_engines_own() {
    let mut session = Session::<Counter>::new((), 3, 0).unwrap();
    session.step(&Inputs::default());
    let mut saves = Saves::<Counter, _>::new(MemoryStore::default());
    saves.save("one", &session, 5).unwrap();
    let text = saves.store().docs["one"].clone();
    let mut device = Pretend::default();
    let name = "save-one.json".to_string();
    device
        .folder
        .files
        .insert(name.clone(), text.clone().into());
    let mut runner = runner();
    frame(&mut runner, &mut device, keys::B);
    assert_eq!(count(&runner), 1, "from the computer");
    device.date = 5;
    device.folder.files.clear();
    let mut runner = Runner::<Counter>::new((), 3).unwrap().with_saves();
    frame(&mut runner, &mut device, keys::A);
    assert_eq!(device.folder.files[&name], text.into_bytes(), "and to it");
}

#[test]
fn a_broken_disk_leaves_the_old_save() {
    for changes in 0..2 {
        let mut device = Pretend::default();
        let mut runner = runner();
        frame(&mut runner, &mut device, keys::A);
        let old = device.folder.files.clone();
        device.folder.breaks_after = Some(changes);
        frame(&mut runner, &mut device, keys::A);
        assert_eq!(device.folder.files["save-one.json"], old["save-one.json"]);
        assert!(
            device.log[0].contains("the disk is broken"),
            "{:?}",
            device.log
        );
        let store = FileStore::new(&mut device.folder);
        assert_eq!(
            store.slots(),
            Ok(vec!["one".to_string()]),
            "half a file is no slot"
        );
        // The disk works again: the next start takes the half away.
        device.folder.breaks_after = None;
        let mut next = self::runner();
        frame(&mut next, &mut device, 0);
        assert_eq!(device.folder.files, old);
    }
}

#[test]
fn being_put_away_saves_once() {
    let mut device = Pretend::default();
    let mut runner = runner();
    runner.suspend(&mut device);
    runner.suspend(&mut device);
    assert_eq!(device.folder.files.len(), 1);
    assert_eq!(
        FileStore::new(&mut device.folder).slots().unwrap(),
        ["away"]
    );
    assert_eq!(count(&runner), 1);
}

#[test]
fn a_slow_save_is_not_caught_up() {
    let mut device = Pretend {
        file_time: 400_000,
        ..Pretend::default()
    };
    let mut runner = runner();
    for keys in [0, keys::A, 0, 0] {
        frame(&mut runner, &mut device, keys);
    }
    assert_eq!(count(&runner), 4);
    assert!(device.folder.uses >= 2);
}

#[test]
fn what_cannot_be_done_is_logged_and_play_goes_on() {
    let mut device = Pretend::default();
    let mut with = runner();
    for keys in [keys::B, keys::LEFT, 0] {
        frame(&mut with, &mut device, keys);
    }
    assert_eq!(count(&with), 3);
    let [missing, unknown] = &device.log[..] else {
        panic!("{:?}", device.log);
    };
    assert!(missing.contains("load: one") && unknown.contains("no slot 9"));
    device
        .folder
        .files
        .insert("save-one.json".into(), vec![0xff, 0xfe]);
    frame(&mut with, &mut device, keys::B);
    assert!(device.log[2].contains("not text"), "{}", device.log[2]);

    let mut without = Runner::<Counter>::new((), 3).unwrap();
    device.log.clear();
    for _ in 0..3 {
        frame(&mut without, &mut device, keys::A);
    }
    assert_eq!(device.log, ["handheld: `save` is not carried here"]);
}
