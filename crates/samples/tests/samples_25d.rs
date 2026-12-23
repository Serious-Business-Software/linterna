use linterna::game::replay::verify;
use linterna::prelude::*;
use render::capture::Capturer;
use render::compose::GameFrame;
use samples::tactics_25d::{Tactics25d, Tactics25dConfig};
use std::collections::HashSet;

fn scripted_tactics_input(t: u32) -> Inputs {
    let mut out = Inputs::default();
    if t % 30 == 5 {
        out.players[0].axis[0] = 1;
    } else if t % 30 == 15 {
        out.players[0].axis[1] = 1;
    } else if t % 30 == 25 {
        out.players[0].buttons = buttons::ACTION;
    }
    out
}

fn run_session<G: Game>(
    config: G::Config,
    seed: u32,
    ticks: u32,
    mut input_at: impl FnMut(u32) -> Inputs,
) -> (Session<G>, StateHash, StateHash, StateHash) {
    let mut session = Session::<G>::new(config, seed, 60).expect("init session");
    let h0 = session.hash();
    let mut h_mid = h0;
    for t in 0..ticks {
        let h = session.step(&input_at(t));
        if t + 1 == ticks / 2 {
            h_mid = h;
        }
    }
    let h_end = session.hash();
    (session, h0, h_mid, h_end)
}

#[test]
fn tactics_25d_300_ticks_deterministic_replay_seek_and_render() {
    let (mut s1, h0, h_mid, h_end) =
        run_session::<Tactics25d>(Tactics25dConfig::default(), 1, 300, scripted_tactics_input);
    let (s2, _, h_mid2, h_end2) =
        run_session::<Tactics25d>(Tactics25dConfig::default(), 1, 300, scripted_tactics_input);
    assert_eq!(h_mid, h_mid2);
    assert_eq!(h_end, h_end2);
    assert_ne!(h0, h_end);
    assert_eq!(s1.state(), s2.state());

    let replay = s1.record();
    assert!(matches!(verify::<Tactics25d>(&replay), Ok(None)));
    assert!(matches!(s1.seek(150), Ok(h) if h == h_mid));

    let mut list_2d = DrawList::default();
    let mut list_3d = DrawList3d::new();
    let mut plan = RenderPlan::default();
    Tactics25d::draw(s1.state(), &mut list_2d);
    Tactics25d::draw_3d(s1.state(), &mut list_3d);
    Tactics25d::render(s1.state(), &mut plan);
    assert_eq!(list_3d.cameras().len(), 1);
    assert!(list_3d.items().len() >= 3);

    let frame = GameFrame::still_3d(
        &list_2d,
        &list_3d,
        &plan,
        Tactics25d::view(s1.state()),
        Tactics25d::background(s1.state()),
        Tactics25d::ambient(s1.state()),
        s1.tick_index(),
        Tactics25d::TICK_RATE,
    );
    assert!(frame.has_3d());

    if cfg!(feature = "d3") {
        let mut cap = Capturer::with_shaders(&[], None).expect("headless capturer");
        let (img, _) = cap.capture_frame(&frame, [320, 180]).expect("capture 3d");
        let mut colors = HashSet::new();
        for px in img.pixels.chunks_exact(4) {
            colors.insert([px[0] / 8, px[1] / 8, px[2] / 8]);
        }
        assert!(
            colors.len() >= 8,
            "expected rich lit 3D frame with distinct shaded buckets, got {}",
            colors.len()
        );
    }
}
