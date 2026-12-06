use fixed::{Fx, WorldPos};
use game::session::Session;
use game::{
    ConfigError, DrawItem, DrawList, Game, Inputs, MouseInput, Settings, Shell, ShellPhase, Space,
    StateHasher, TickCtx, View, buttons, mouse_buttons,
};

struct Quiet;

impl Game for Quiet {
    type Config = ();
    type State = u32;
    const NAME: &'static str = "quiet";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), seed: u32) -> Result<u32, ConfigError> {
        Ok(seed)
    }

    fn tick(state: &mut u32, _: &Inputs, _: &mut TickCtx) {
        *state += 1;
    }

    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }

    fn draw(_: &u32, _: &mut DrawList) {}

    fn view(_: &u32) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(100),
        }
    }
}

fn control(x: i8, y: i8, buttons: u16) -> Inputs {
    let mut input = Inputs::default();
    input.players[0].axis = [x, y];
    input.players[0].buttons = buttons;
    input
}

fn settings_session() -> Session<Shell<Quiet>> {
    let mut s = Session::<Shell<Quiet>>::new((), 9, 4).unwrap();
    s.step(&control(0, -1, 0));
    s.step(&control(0, 0, buttons::START));
    assert_eq!(s.state().phase(), ShellPhase::Settings);
    s
}

#[test]
fn three_volume_sliders_use_steps_and_clamp_without_changing_gameplay() {
    let mut s = settings_session();
    let baseline = s.state().inner_hash();
    assert_eq!(s.state().settings(), Settings::default());
    s.step(&control(-1, 0, 0));
    assert_eq!(s.state().settings().master, 90);
    s.step(&control(-1, 0, 0));
    assert_eq!(s.state().settings().master, 90);
    for _ in 0..12 {
        s.step(&Inputs::default());
        s.step(&control(-1, 0, 0));
    }
    assert_eq!(s.state().settings().master, 0);
    s.step(&control(1, -1, 0));
    assert_eq!(s.state().settings().music, 100);
    s.step(&control(-1, 0, 0));
    s.step(&control(0, -1, 0));
    s.step(&control(-1, 0, 0));
    assert_eq!(
        s.state().settings(),
        Settings {
            master: 0,
            music: 90,
            effects: 90
        }
    );
    s.step(&control(0, 0, buttons::BACK));
    assert_eq!(s.state().phase(), ShellPhase::Title);
    assert_eq!(s.state().settings().effects, 90);
    assert_eq!(s.state().inner_hash(), baseline);
}

#[test]
fn volume_only_edits_leave_the_shell_hash_equal() {
    let mut s = settings_session();
    let mut unchanged = s.clone();
    s.step(&control(-1, 0, 0));
    unchanged.step(&Inputs::default());
    assert_ne!(s.state().settings(), unchanged.state().settings());
    assert_eq!(s.hash(), unchanged.hash());
}

#[test]
fn mouse_can_drag_a_slider_and_its_value_is_drawn_in_screen_space() {
    let mut s = settings_session();
    let mut mouse = MouseInput {
        pos: WorldPos::from_units(Fx::from_int(650), Fx::from_int(290)),
        buttons: mouse_buttons::LEFT,
        wheel: 0,
    };
    s.step(&Inputs {
        mouse: Some(mouse),
        ..Inputs::default()
    });
    assert_eq!(s.state().settings().master, 50);
    mouse.pos = WorldPos::from_units(Fx::from_int(900), Fx::from_int(290));
    s.step(&Inputs {
        mouse: Some(mouse),
        ..Inputs::default()
    });
    assert_eq!(s.state().settings().master, 100);
    mouse.pos = WorldPos::from_units(Fx::from_int(400), Fx::from_int(290));
    s.step(&Inputs {
        mouse: Some(mouse),
        ..Inputs::default()
    });
    assert_eq!(s.state().settings().master, 0);

    let mut out = DrawList::default();
    Shell::<Quiet>::draw(s.state(), &mut out);
    let labels: Vec<_> = out
        .items()
        .iter()
        .enumerate()
        .filter_map(|(i, (_, _, item))| {
            if let DrawItem::Text { text, .. } = item {
                assert_eq!(out.space(i), Space::Screen);
                Some(text.as_str())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        labels,
        [
            "Settings",
            "Master 0%",
            "Music 100%",
            "Effects 100%",
            "Back"
        ]
    );
}
