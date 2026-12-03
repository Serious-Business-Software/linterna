use game::session::Session;
use game::{Inputs, Shell, ShellPhase, buttons};
use lantern::{Lantern, LanternConfig};
use pong::{Controller, Pong, PongConfig};

#[test]
fn lantern_keeps_its_restart_button_at_the_end_of_a_shell_run() {
    let config = LanternConfig {
        bot: true,
        ..LanternConfig::default()
    };
    let mut bare = Session::<Lantern>::new(config.clone(), 1, 600).unwrap();
    let mut shell = Session::<Shell<Lantern>>::new(config, 1, 600).unwrap();
    let mut start = Inputs::default();
    start.players[0].buttons = buttons::START;
    shell.step(&start);

    for _ in 0..600 {
        let hash = bare.step(&Inputs::default());
        shell.step(&Inputs::default());
        assert_eq!(shell.state().inner_hash(), hash);
    }
    assert_ne!(bare.state().phase, lantern::Phase::Playing);
    assert_ne!(bare.state().ticks, 0);

    let hash = bare.step(&start);
    shell.step(&start);
    assert_eq!(shell.state().phase(), ShellPhase::Playing);
    assert_eq!(shell.state().inner_hash(), hash);
    assert_eq!(shell.state().inner().ticks, 0);
}

#[test]
fn pong_keeps_its_restart_button_after_a_shell_match() {
    let config = PongConfig {
        win_score: 1,
        p1: Controller::Bot,
        p2: Controller::Bot,
        ..PongConfig::default()
    };
    let mut bare = Session::<Pong>::new(config.clone(), 7, 600).unwrap();
    let mut shell = Session::<Shell<Pong>>::new(config, 7, 600).unwrap();
    let mut start = Inputs::default();
    start.players[0].buttons = buttons::START;
    shell.step(&start);
    for _ in 0..4000 {
        let hash = bare.step(&Inputs::default());
        shell.step(&Inputs::default());
        if matches!(bare.state().phase, pong::Phase::Won { .. }) {
            assert_eq!(shell.state().inner_hash(), hash);
            break;
        }
    }
    assert!(matches!(bare.state().phase, pong::Phase::Won { .. }));

    let hash = bare.step(&start);
    shell.step(&start);
    assert_eq!(shell.state().phase(), ShellPhase::Playing);
    assert_eq!(shell.state().inner_hash(), hash);
    assert_eq!(shell.state().inner().scores, [0, 0]);
}
