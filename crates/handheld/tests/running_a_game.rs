//! A whole game on the pretend device: its ticks, its inputs, its rows, and being put away.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::one_bit::OneBit;
use game::session::Session;
use game::{
    Color, ConfigError, DrawItem, DrawList, Game, Inputs, Screen, Space, StateHasher, TickCtx,
    buttons,
};
use handheld::pretend::Pretend;
use handheld::{Buttons, CrankReading, Runner, StartError, keys};

/// Writes down every tick it was given, and draws a bar whose row is the crank's notches.
struct Diary;

#[derive(Clone, Debug, Default, serde::Serialize)]
struct Page {
    ticks: u32,
    seen: Vec<(u16, i16)>,
    bar: i32,
    fast: bool,
}

const SCREEN: Screen = Screen {
    size: [64, 48],
    ..Screen::LANDSCAPE
};

impl Game for Diary {
    type Config = bool;
    type State = Page;
    const NAME: &'static str = "diary";
    const TICK_RATE: u32 = 50;
    const SCREEN: Screen = SCREEN;
    const CRANK: bool = true;
    const ONE_BIT: Option<OneBit> = Some(OneBit::THRESHOLD);
    fn init(works: &bool, _: u32) -> Result<Page, ConfigError> {
        match works {
            true => Ok(Page::default()),
            false => Err(ConfigError::Invalid {
                field: "works".into(),
                problem: "is false".into(),
            }),
        }
    }
    fn tick(page: &mut Page, inputs: &Inputs, ctx: &mut TickCtx) {
        let change = inputs.crank.map_or(-1, |c| c.change);
        page.ticks += 1;
        page.bar += i32::from(change) / 100;
        page.seen.push((inputs.players[0].buttons, change));
        page.fast = inputs.players[0].buttons == buttons::SECONDARY;
        ctx.haptic(game::haptics::Haptic::Light);
        ctx.submit_score(0, 1);
    }
    fn hash(page: &Page, h: &mut StateHasher) {
        h.write(&page.ticks);
        h.write(&page.bar);
        for (buttons, change) in &page.seen {
            h.write(buttons);
            h.write(change);
        }
    }
    fn tick_scale(page: &Page) -> u32 {
        if page.fast { 100 } else { 1 }
    }
    fn draw(page: &Page, out: &mut DrawList) {
        let bar = DrawItem::Rect {
            center: WorldPos::from_units(
                Fx::from_int(32),
                Fx::from_int(page.bar) + Fx::ratio(1, 2),
            ),
            half: Vec2Fx::new(Fx::from_int(32), Fx::ratio(1, 2)),
            color: Color::Black,
        };
        out.push_in(Space::Screen, 1, false, bar);
        let light = DrawItem::Light {
            center: WorldPos::default(),
            radius: Fx::ONE,
            color: Color::White,
            intensity: 1,
        };
        out.push(2, false, light);
    }
}

/// A runner and a device whose crank points straight up, one frame in.
fn started() -> (Runner<Diary>, Pretend) {
    let mut device = Pretend {
        clock: 5_000_000,
        crank: Some(CrankReading::default()),
        ..Pretend::default()
    };
    let mut runner = Runner::<Diary>::recorded(true, 7).unwrap();
    assert_eq!(runner.refresh_rate(), 50);
    assert!(runner.frame(&mut device));
    (runner, device)
}

fn next(runner: &mut Runner<Diary>, device: &mut Pretend) -> bool {
    device.clock += 20_000;
    runner.frame(device)
}

fn turn(device: &mut Pretend, degrees: u32) {
    device.crank.as_mut().unwrap().angle += degrees * 100;
}

#[test]
fn only_the_rows_that_changed_are_shown() {
    let (mut runner, mut device) = started();
    assert_eq!(device.shown, vec![0..48; 1], "all of the first");
    assert!(!next(&mut runner, &mut device), "nothing moved");
    assert_eq!(device.shows, 1);
    turn(&mut device, 5);
    assert!(next(&mut runner, &mut device));
    assert_eq!(device.shown, [0..1, 5..6]);
    turn(&mut device, 1);
    next(&mut runner, &mut device);
    assert_eq!(device.shown, vec![5..7; 1]);
    assert!(device.shows_all_of(runner.picture()));
    assert!(!device.white(3, 6) && device.white(3, 5) && device.white(3, 0));
    // A call too early for a tick draws nothing.
    let shows = device.shows;
    turn(&mut device, 9);
    device.clock += 5_000;
    assert!(!runner.frame(&mut device));
    assert_eq!((device.shows, runner.session().tick_index()), (shows, 4));
}

#[test]
fn what_a_player_does_is_a_replay_of_the_engine() {
    let (mut runner, mut device) = started();
    for i in 0..200u32 {
        device.buttons = Buttons {
            held: if i % 7 < 3 { keys::A } else { 0 },
            pressed: if i % 11 == 0 { keys::MENU } else { 0 },
        };
        turn(&mut device, i % 5);
        next(&mut runner, &mut device);
    }
    let session = runner.session();
    assert_eq!(session.tick_index(), 201);
    let replay = session.record();
    let mut again = Session::<Diary>::from_replay(&replay, 1_000).unwrap();
    for (inputs, hash) in replay.inputs.iter().zip(&replay.hashes) {
        assert_eq!(&again.step(inputs).to_hex(), hash);
    }
    assert_eq!(again.hash(), session.hash());
    assert_eq!(again.state().seen[1], (buttons::ACTION | buttons::START, 0));
    assert_eq!(again.state().seen[5], (0, 400));
}

#[test]
fn being_put_away_is_two_ticks_and_no_time() {
    let (mut runner, mut device) = started();
    device.buttons.held = keys::A;
    next(&mut runner, &mut device);
    turn(&mut device, 90);
    runner.suspend(&mut device);
    runner.suspend(&mut device);
    device.clock += 3_600_000_000;
    turn(&mut device, 45);
    device.buttons.held = 0;
    device.display.clear();
    assert!(runner.frame(&mut device));
    assert!(device.shows_all_of(runner.picture()), "every row again");
    next(&mut runner, &mut device);
    let seen = &runner.session().state().seen;
    let away = (buttons::BACKGROUNDED, -1);
    assert_eq!(
        seen[1..],
        [(buttons::ACTION, 0), away, (buttons::RESUMED, 0), (0, 0)]
    );
    // The same when the device says so itself.
    runner.suspend(&mut device);
    runner.resume();
    next(&mut runner, &mut device);
    let seen = &runner.session().state().seen;
    assert_eq!(seen[5..], [away, (buttons::RESUMED, 0)]);
}

#[test]
fn a_game_can_ask_for_faster_time_up_to_eight() {
    let (mut runner, mut device) = started();
    device.buttons.held = keys::B;
    next(&mut runner, &mut device);
    next(&mut runner, &mut device);
    assert_eq!(runner.session().tick_index(), 1 + 1 + 8);
}

#[test]
fn what_is_not_carried_is_said_once() {
    let (mut runner, mut device) = started();
    for _ in 0..5 {
        next(&mut runner, &mut device);
    }
    let [haptic, score, light] = &device.log[..] else {
        panic!("{:?}", device.log);
    };
    assert!(haptic.contains("`haptic`") && score.contains("`high_score`"));
    assert!(light.contains("light"), "{light}");
}

#[test]
fn a_long_game_keeps_no_replay() {
    let mut device = Pretend::default();
    let mut runner = Runner::<Diary>::new(true, 7).unwrap();
    for _ in 0..50 {
        next(&mut runner, &mut device);
    }
    assert_eq!(runner.session().tick_index(), 50);
    assert!(runner.session().recorded_inputs().is_empty());
    assert!(runner.session().try_record().is_err());
    assert_eq!(runner.session().state().seen[0], (0, -1), "no crank here");
}

/// Another game with one thing wrong for a handheld.
struct Wrong<const RATE: u32, const ONE_BIT: bool>;

impl<const RATE: u32, const ONE_BIT: bool> Game for Wrong<RATE, ONE_BIT> {
    type Config = ();
    type State = ();
    const NAME: &'static str = "wrong";
    const TICK_RATE: u32 = RATE;
    const ONE_BIT: Option<OneBit> = if ONE_BIT { Some(OneBit::PATTERN) } else { None };
    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
}

#[test]
fn a_game_that_cannot_run_says_why() {
    let error = |result: Result<(), StartError>| result.unwrap_err();
    let rate = error(Runner::<Wrong<40, true>>::new((), 1).map(drop));
    assert_eq!(rate, StartError::TickRate(40));
    assert!(rate.to_string().contains("40 ticks"));
    let colour = error(Runner::<Wrong<50, false>>::new((), 1).map(drop));
    assert_eq!(colour, StartError::NotOneBit);
    let config = error(Runner::<Diary>::new(false, 1).map(drop));
    assert!(config.to_string().contains("is false"), "{config}");
    assert!(Runner::<Wrong<60, true>>::new((), 1).is_ok());
}
