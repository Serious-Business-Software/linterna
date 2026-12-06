//! Desktop cross-platform fixture and frozen replay checks for the shared input seam.

use game::replay::{load_game_replay, verify};
use game::session::Session;
use game::{Game, Inputs, SaveSlot, Shell, ShellPhase, Space};
use lantern::Lantern;
use pong::Pong;
use render::draw_list::camera_for_view;
use render::present::Camera;
use runtime::bindings::ActionMap as LegacyMap;
use runtime::input::{
    DeviceEvent as D, HostEvent as H, InputBackend, KeyCode, MouseButton, PadAxis, PadButton,
    PadId, Rumble, RumbleError, RunnerInput, import_legacy,
};

const VIEWPORT: [u32; 2] = [1280, 720];

fn camera() -> Camera {
    Camera::follow(fixed::WorldPos::default(), 10., 16. / 9.)
}

fn batches() -> [Vec<H>; 3] {
    [
        vec![
            H::Device(D::Key(KeyCode::KeyD, true)),
            H::Device(D::Pointer([640., 360.])),
            H::Device(D::MouseButton(MouseButton::Left, true)),
            H::Device(D::PadConnected(3)),
            H::Device(D::PadAxis(3, PadAxis::LeftX, 1.)),
            H::Device(D::PadConnected(9)),
            H::Device(D::PadButton(9, PadButton::South, true)),
        ],
        vec![
            H::Device(D::WheelLines(1.5)),
            H::Device(D::PadDisconnected(3)),
        ],
        vec![
            H::Device(D::WheelPixels(8.)),
            H::Device(D::Key(KeyCode::KeyD, false)),
        ],
    ]
}

struct Frames(Vec<Vec<H>>);

impl InputBackend for Frames {
    fn drain(&mut self, out: &mut Vec<H>) {
        if !self.0.is_empty() {
            out.extend(self.0.remove(0));
        }
    }

    fn rumble(&mut self, _pad: PadId, _effect: Rumble) -> Result<(), RumbleError> {
        Err(RumbleError::Unsupported)
    }
}

fn golden(name: &str) -> Vec<Inputs> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/input-contract")
        .join(name);
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn desktop_and_scripted_batches_match_the_cross_platform_fixture() {
    let expected = golden("same-batches.json");
    let map = || import_legacy(&LegacyMap::default()).unwrap();

    let mut desktop = RunnerInput::new(map(), VIEWPORT);
    let mut queued = vec![];
    for frame in batches() {
        for event in frame {
            desktop.push(event);
        }
        desktop.begin_frame();
        queued.push(desktop.take_tick_inputs(&camera(), Space::Screen));
    }

    let mut scripted = RunnerInput::from_adapters(
        map(),
        VIEWPORT,
        [Box::new(Frames(batches().to_vec())) as Box<dyn InputBackend>],
    );
    let mut adapted = vec![];
    for _ in 0..3 {
        scripted.begin_frame();
        adapted.push(scripted.take_tick_inputs(&camera(), Space::Screen));
    }

    assert_eq!(queued, expected);
    assert_eq!(adapted, expected);
}

fn frozen(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/input-contract")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn verify_legacy<G: Game>(replay_hash: &str, save_hash: &str) {
    let name = G::NAME;
    let bytes = frozen(&format!("{name}-replay.json"));
    let replay = load_game_replay(&bytes).unwrap();
    assert_eq!(replay.version, 1);
    assert_eq!(verify::<G>(&replay).unwrap(), None);
    assert_eq!(replay.hashes.last().unwrap(), replay_hash);

    let mut runner = RunnerInput::new(
        app::game_runner::runner_input_map(&LegacyMap::default()).unwrap(),
        VIEWPORT,
    );
    runner.push_device(D::Key(KeyCode::Space, true));
    runner.begin_frame();
    let session = Session::<G>::from_json(replay.config.clone(), replay.seed, u32::MAX).unwrap();
    let camera = camera_for_view(&G::view(session.state()), 16. / 9.);
    assert_eq!(
        runner.take_tick_inputs(&camera, G::mouse_space(session.state())),
        replay.inputs[0]
    );

    let short = load_game_replay(&frozen(&format!("{name}-short-replay.json"))).unwrap();
    assert_eq!(short, replay);
    assert_eq!(verify::<G>(&short).unwrap(), None);

    let bytes = frozen(&format!("{name}-shell.json"));
    let slot: SaveSlot = serde_json::from_str(&bytes).unwrap();
    assert_eq!(slot.hash, save_hash);
    let mut session = Shell::<G>::load_session(slot, 2).unwrap();
    assert_eq!(session.hash().to_hex(), save_hash);
    assert_eq!(session.tick_index(), 7);
    assert_eq!(session.state().phase(), ShellPhase::Playing);
    assert_eq!(session.seek(7).unwrap().to_hex(), save_hash);
}

#[test]
fn desktop_replay_and_shell_fixtures_still_verify() {
    verify_legacy::<Pong>("36c22fa30c3a0518", "c87991358d0e0472");
    verify_legacy::<Lantern>("1c9293ff0315e9d4", "5703cf48951190ec");
}
