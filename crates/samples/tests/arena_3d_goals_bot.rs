#![cfg(feature = "d3")]

use linterna::fixed::Rng;
use linterna::game::Inputs;
use linterna::game::session::Session;
use linterna::goals::Bot;
use samples::arena_3d::{Arena3d, Arena3dPathBot, Config};

#[test]
fn goals_bot_completes_multistory_arena3d_deterministically() {
    let run = |seed: u32| {
        let cfg = Config::default();
        let mut session = Session::<Arena3d>::new(cfg.clone(), seed, 60).unwrap();
        let mut bot = Arena3dPathBot::start(&cfg, session.state(), 0);
        let mut rng = Rng::new(seed);
        for _ in 0..600 {
            let intent = bot.intent(session.state(), session.tick_index(), &mut rng);
            let mut inputs = Inputs::default();
            inputs.players[0] = intent.player;
            inputs.aim[0] = intent.aim;
            session.step(&inputs);
        }
        assert_eq!(session.state().remaining_objectives(), 0);
        assert!(!session.event_positions_3d().is_empty());
        session.hash()
    };
    for seed in [1, 2, 3] {
        assert_eq!(run(seed), run(seed));
    }
}
