use crate::input_fixture::Fixture;
use crate::input_resolver::manifest;
use crate::input_touch_source::TouchDriver;
use game::replay::{GameReplay, load_game_replay, verify};
use game::session::Session;
use game::{ConfigError, DrawList, Fx, Game, Inputs, PlayerInput, StateHasher, TickCtx, View};
use pong::Pong;
use runtime::input::{
    ActionMap, Binding, DeviceEvent as D, DigitalSource, HostEvent as H, InputBackend, KeyCode,
    PadAxis, PadButton, Rumble, RumbleError, TouchPhase,
};

pub trait RumbleDriver: InputBackend {
    fn enqueue(&mut self, events: Vec<H>);
    fn take_output(&mut self) -> Vec<(runtime::input::PadId, Rumble)>;
}

fn play_with_output(
    input: &mut Fixture,
    backend: &mut impl RumbleDriver,
    output: bool,
) -> (GameReplay, Vec<Result<(), RumbleError>>) {
    let mut session = Session::<Pong>::new(Default::default(), 19, 2).unwrap();
    let mut results = vec![];
    let effect = Rumble {
        low: 4096,
        high: 1024,
        duration_ms: 50,
    };
    for (events, request) in [
        (
            vec![
                H::Device(D::PadConnected(19)),
                H::Device(D::PadConnected(7)),
                H::Device(D::PadButton(19, PadButton::South, true)),
            ],
            Some((1, effect)),
        ),
        (
            vec![H::Device(D::Focus(false))],
            Some((1, Rumble::default())),
        ),
        (
            vec![H::Device(D::PadDisconnected(7)), H::Device(D::Focus(true))],
            None,
        ),
    ] {
        backend.enqueue(events);
        let sampled = input.frame(backend, 1)[0];
        session.step(&sampled);
        if let Some((slot, effect)) = request
            && output
            && let Some(pad) = input.live.pad_for_player(slot)
        {
            results.push(backend.rumble(pad, effect));
        }
    }
    if output {
        results.push(backend.rumble(7, Rumble::default()));
    }
    (session.record(), results)
}

pub fn rumble_cases(
    fixture: impl Fn() -> Fixture,
    supported: &mut impl RumbleDriver,
    unsupported: &mut impl RumbleDriver,
    headless: &mut impl RumbleDriver,
) {
    let (recording, results) = play_with_output(&mut fixture(), supported, true);
    assert_eq!(results, [Ok(()), Ok(()), Err(RumbleError::Disconnected)]);
    assert_eq!(
        supported.take_output(),
        [
            (
                7,
                Rumble {
                    low: 4096,
                    high: 1024,
                    duration_ms: 50
                }
            ),
            (7, Rumble::default()),
        ]
    );
    let (no_output, results) = play_with_output(&mut fixture(), unsupported, true);
    assert_eq!(
        results,
        [
            Err(RumbleError::Unsupported),
            Err(RumbleError::Unsupported),
            Err(RumbleError::Disconnected),
        ]
    );
    assert!(unsupported.take_output().is_empty());
    let (disabled, results) = play_with_output(&mut fixture(), headless, false);
    assert_eq!(disabled, recording);
    assert_eq!(no_output, recording);
    assert!(results.is_empty());
    assert!(headless.take_output().is_empty());
    assert_eq!(verify::<Pong>(&recording).unwrap(), None);
}

fn load_and_seek(recording: &GameReplay) {
    let json = serde_json::to_string(recording).unwrap();
    let replay = load_game_replay(&json).unwrap();
    assert_eq!(&replay, recording);
    assert_eq!(verify::<Pong>(&replay).unwrap(), None);
    let mut reconstructed =
        Session::<Pong>::from_json(replay.config.clone(), replay.seed, u32::MAX).unwrap();
    for (input, hash) in replay.inputs.iter().zip(&replay.hashes) {
        assert_eq!(reconstructed.step(input).to_hex(), *hash);
    }
    assert_eq!(
        reconstructed.seek(0).unwrap(),
        Session::<Pong>::new(Default::default(), replay.seed, 2)
            .unwrap()
            .hash()
    );
    for (tick, hash) in replay.hashes.iter().enumerate().rev() {
        assert_eq!(
            reconstructed.seek((tick + 1) as u32).unwrap().to_hex(),
            *hash
        );
    }
    assert_eq!(reconstructed.record(), replay);
}

pub fn replay_cases(input: &mut Fixture, web: &mut impl TouchDriver) {
    let mut session = Session::<Pong>::new(Default::default(), 19, u32::MAX).unwrap();
    let rebound = Binding::Button(vec![DigitalSource::Key(KeyCode::KeyE), DigitalSource::Tap]);
    let mut overrides: [runtime::input::PlayerBindings; 4] = Default::default();
    overrides[0].insert("action".into(), rebound);
    input
        .live
        .set_map(ActionMap::from_profile(&manifest(), &overrides).unwrap());

    let tap = [TouchPhase::Start, TouchPhase::End];
    let step = |session: &mut Session<Pong>, input: Inputs| {
        assert_eq!(
            input.players[0],
            PlayerInput {
                axis: [0, 0],
                buttons: 1
            }
        );
        session.step(&input);
    };
    step(
        &mut session,
        input.tick(&[H::Device(D::Key(KeyCode::KeyE, true))]),
    );
    web.enqueue(vec![H::Device(D::Key(KeyCode::KeyE, false))]);
    for phase in tap {
        web.contact(1, phase, [25., 25.]);
    }
    step(&mut session, input.frame(web, 1)[0]);

    let original = session.record();
    input
        .live
        .set_map(ActionMap::from_profile(&manifest(), &Default::default()).unwrap());
    assert_eq!(
        input
            .tick(&[H::Device(D::Key(KeyCode::KeyE, true))])
            .players[0]
            .buttons,
        0
    );
    load_and_seek(&original);
    assert_eq!(session.seek(2).unwrap().to_hex(), original.hashes[1]);
}

struct AimProbe;

impl Game for AimProbe {
    type Config = ();
    type State = Inputs;
    const NAME: &'static str = "aim-probe";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _: u32) -> Result<Inputs, ConfigError> {
        Ok(Inputs::default())
    }
    fn tick(state: &mut Inputs, inputs: &Inputs, _: &mut TickCtx) {
        *state = *inputs;
    }
    fn hash(state: &Inputs, hash: &mut StateHasher) {
        for slot in state.aim {
            hash.write_u32(u32::from(slot.is_some()));
            if let Some([x, y]) = slot {
                hash.write_i32(i32::from(x));
                hash.write_i32(i32::from(y));
            }
        }
    }
    fn draw(_: &Inputs, _: &mut DrawList) {}
    fn view(_: &Inputs) -> View {
        View {
            center: Default::default(),
            half_height: Fx::ONE,
        }
    }
}

pub fn aim_cases(input: &mut Fixture) {
    let mut session = Session::<AimProbe>::new((), 19, u32::MAX).unwrap();
    input.live.ingest(&[H::Device(D::PadConnected(8))]);
    for (x, y, expected) in [
        (0., 0., None),
        (0.25, 0., None),
        (0.2, 0.2, Some([6553, 6553])),
        (4., -2., Some([i16::MAX, -i16::MAX])),
        (f32::NAN, f32::INFINITY, None),
    ] {
        let sampled = input.tick(&[
            H::Device(D::PadAxis(8, PadAxis::RightX, x)),
            H::Device(D::PadAxis(8, PadAxis::RightY, y)),
        ]);
        assert_eq!(sampled.aim(0), expected);
        assert_eq!(sampled.aim[1..], [None; 3]);
        let json = serde_json::to_string(&sampled).unwrap();
        assert_eq!(json.contains("\"aim\""), expected.is_some());
        session.step(&sampled);
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/input-contract/recording-aim.json");
    let expected: Vec<Inputs> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let recording = session.record();
    assert_eq!(recording.inputs, expected);
    let replay = load_game_replay(&serde_json::to_string(&recording).unwrap()).unwrap();
    assert_eq!(replay, recording);
    assert_eq!(verify::<AimProbe>(&replay).unwrap(), None);
    for tick in [3, 1, 4, 5] {
        assert_eq!(
            session.seek(tick).unwrap().to_hex(),
            replay.hashes[tick as usize - 1]
        );
        assert_eq!(*session.state(), expected[tick as usize - 1]);
    }
}
