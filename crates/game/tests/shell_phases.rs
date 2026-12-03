use fixed::{Fx, WorldPos};
use game::session::Session;
use game::{
    ConfigError, DrawItem, DrawList, Game, Inputs, MouseInput, Shell, ShellPhase, Space,
    StateHasher, TickCtx, View, buttons, mouse_buttons,
};

struct Counter;

impl Game for Counter {
    type Config = u32;
    type State = [u32; 2];
    const NAME: &'static str = "Counter";
    const TICK_RATE: u32 = 60;

    fn init(config: &u32, seed: u32) -> Result<Self::State, ConfigError> {
        Ok([0, seed ^ config])
    }

    fn tick(state: &mut Self::State, inputs: &Inputs, ctx: &mut TickCtx) {
        state[0] += 1;
        let mouse = inputs.mouse.map_or(0, |mouse| mouse.pos.local[0].raw());
        state[1] = state[1].rotate_left(1)
            ^ ctx.rand(3, 5)
            ^ u32::from(inputs.players[0].buttons)
            ^ inputs.players[0].axis[0] as u32
            ^ mouse as u32;
        ctx.emit("tick", ctx.tick(), state[1] as i32);
    }

    fn hash(state: &Self::State, h: &mut StateHasher) {
        for &value in state {
            h.write_u32(value);
        }
    }

    fn draw(_: &Self::State, _: &mut DrawList) {}

    fn view(_: &Self::State) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(60),
        }
    }
}

fn control(buttons: u16, y: i8) -> Inputs {
    let mut input = Inputs::default();
    input.players[0].buttons = buttons;
    input.players[0].axis[1] = y;
    input
}

fn labels(shell: &Shell<Counter>) -> Vec<String> {
    let mut out = DrawList::default();
    Shell::<Counter>::draw(shell, &mut out);
    out.items()
        .iter()
        .enumerate()
        .filter_map(|(i, (_, _, item))| {
            if let DrawItem::Text { text, .. } = item {
                assert_eq!(out.space(i), Space::Screen);
                Some(text.clone())
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn start_pauses_and_back_resumes_without_ticking_the_game() {
    let mut session = Session::<Shell<Counter>>::new(0, 7, 1).unwrap();
    assert_eq!(session.state().phase(), ShellPhase::Title);
    assert_eq!(labels(session.state()), ["Counter", "Play", "Settings"]);
    assert_eq!(
        Shell::<Counter>::mouse_space(session.state()),
        Space::Screen
    );
    let start = control(buttons::START, 0);
    session.step(&start);
    assert_eq!(session.state().phase(), ShellPhase::Playing);
    assert_eq!(session.state().inner()[0], 0);
    assert_eq!(Shell::<Counter>::mouse_space(session.state()), Space::World);

    session.step(&Inputs::default());
    let playing = session.hash();
    let inner = session.state().inner_hash();
    session.step(&start);
    assert_eq!(session.state().phase(), ShellPhase::Paused);
    assert_ne!(session.hash(), playing);
    assert_eq!(
        labels(session.state()),
        ["Paused", "Resume", "Settings", "Quit to title"]
    );
    for _ in 0..10 {
        session.step(&start);
        assert_eq!(session.state().inner()[0], 1);
        assert_eq!(session.state().inner_hash(), inner);
        assert!(session.events().is_empty());
    }
    session.step(&control(buttons::BACK, 0));
    assert_eq!(session.state().phase(), ShellPhase::Playing);
    assert_eq!(session.state().inner()[0], 1);
}

#[test]
fn direction_and_confirm_open_settings_and_quit_to_title() {
    let mut s = Session::<Shell<Counter>>::new(0, 7, 5).unwrap();
    let start = control(buttons::START, 0);
    let down = control(0, -1);
    let back = control(buttons::BACK, 0);
    let idle = Inputs::default();

    s.step(&down);
    s.step(&start);
    assert_eq!(s.state().phase(), ShellPhase::Settings);
    s.step(&back);
    assert_eq!(s.state().phase(), ShellPhase::Title);
    s.step(&start);
    s.step(&idle);
    s.step(&start);
    s.step(&control(buttons::START, 1));
    s.step(&start);
    s.step(&idle);
    s.step(&start);
    assert_eq!(s.state().phase(), ShellPhase::Title);
    assert_eq!(s.state().inner()[0], 0);
}

#[test]
fn mouse_release_activates_play() {
    let mut s = Session::<Shell<Counter>>::new(0, 7, 5).unwrap();
    let mut mouse = MouseInput {
        pos: WorldPos::from_units(Fx::from_int(640), Fx::from_int(302)),
        buttons: mouse_buttons::LEFT,
        wheel: 0,
    };
    s.step(&Inputs {
        mouse: Some(mouse),
        ..Inputs::default()
    });
    assert_eq!(s.state().phase(), ShellPhase::Title);
    mouse.buttons = 0;
    s.step(&Inputs {
        mouse: Some(mouse),
        ..Inputs::default()
    });
    assert_eq!(s.state().phase(), ShellPhase::Playing);
}

#[test]
fn gameplay_matches_the_bare_game_tick_by_tick_even_after_a_pause() {
    let mut bare = Session::<Counter>::new(13, 7, 12).unwrap();
    let mut shell = Session::<Shell<Counter>>::new(13, 7, 12).unwrap();
    shell.step(&control(buttons::START, 0));
    assert_eq!(shell.state().inner_hash(), bare.hash());
    for tick in 0..120 {
        if tick == 52 {
            shell.step(&control(buttons::BACK, 0));
            for _ in 0..15 {
                shell.step(&Inputs::default());
            }
            shell.step(&control(buttons::START, 0));
        }
        let mut input = control(buttons::ACTION * (tick % 2), 0);
        input.players[0].axis[0] = (tick % 3) as i8 - 1;
        let hash = bare.step(&input);
        shell.step(&input);
        assert_eq!(shell.state().inner_hash(), hash, "gameplay tick {tick}");
        assert_eq!(shell.events(), bare.events());
    }
}
