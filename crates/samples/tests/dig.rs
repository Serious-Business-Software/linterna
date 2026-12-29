//! The dig sample: a scripted player bores through the hill, and the tunnel replays, saves, rewinds and shows.

use linterna::game::replay::verify;
use linterna::prelude::*;
use linterna::saves::SaveFile;
use samples::dig::{Dig, DigConfig, ORE, ROCK, SOIL, THROUGH, tunnel};

fn after(ticks: u32) -> Session<Dig> {
    let mut session = Session::<Dig>::new(DigConfig::default(), 7, 60).unwrap();
    for tick in 0..ticks {
        session.step(&tunnel(tick));
    }
    session
}

fn along(z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::ZERO, Fx::ratio(5, 2), Fx::from_int(z))
}

#[test]
fn a_player_digs_through_the_hill() {
    let fresh = after(0);
    let hill = &fresh.state().ground;
    assert!(hill.distance(along(24)) > Fx::ZERO && hill.distance(along(-26)) > Fx::ZERO);
    assert!((-12..4).all(|z| hill.distance(along(z)) < Fx::ZERO));
    let inside: Vec<_> = (-14..8)
        .filter_map(|z| hill.material_at(along(z)))
        .collect();
    for material in [SOIL, ROCK, ORE] {
        assert!(inside.contains(&material), "{material} on the way");
    }

    let done = after(THROUGH);
    let state = done.state();
    assert!(state.eye.z < Fx::from_int(-20), "{:?}", state.eye);
    assert!((-26..24).all(|z| state.ground.distance(along(z)) > Fx::ZERO));
    // A tunnel 2.5 m wide through up to 6 m of ore is up to 29 cubic metres.
    let ore = state.ore.raw() >> 16;
    assert!((10..30).contains(&ore), "{ore}");
    assert!(!state.too_hard && state.ground.edited_chunks() < 100);
}

#[test]
fn without_the_drill_the_hill_is_solid() {
    let mut session = after(0);
    for tick in 0..THROUGH {
        let mut inputs = tunnel(tick);
        inputs.players[0].buttons = 0;
        session.step(&inputs);
        let state = session.state();
        assert!(state.ground.distance(state.eye) >= Fx::ratio(2, 5));
    }
    assert!(session.state().eye.z > Fx::from_int(2));
}

#[test]
fn a_tunnel_replays_rewinds_and_saves() {
    const END: u32 = 300;
    const EARLIER: u32 = 260;
    let mut session = Session::<Dig>::new(DigConfig::default(), 7, 60).unwrap();
    let hashes: Vec<_> = (0..END).map(|tick| session.step(&tunnel(tick))).collect();
    let state = session.state();
    assert!(state.ground.edited_chunks() > 5, "well into the hill");
    assert!(session.snapshot_bytes() > 0, "the tunnel is weighed");
    let replay = session.record();
    assert!(matches!(verify::<Dig>(&replay), Ok(None)));

    let earlier = hashes[EARLIER as usize - 1];
    assert_eq!(session.seek(EARLIER).unwrap(), earlier);
    let text = SaveFile::of(&session, 0).unwrap().to_json();
    // The hill itself is a formula, so only the tunnel takes room.
    assert!(text.len() < 200_000, "{} bytes", text.len());
    let save = SaveFile::from_json(&text).unwrap();
    let mut loaded = save.into_session::<Dig>(60).unwrap();
    assert_eq!(loaded.hash(), earlier);
    for tick in EARLIER..END {
        assert_eq!(loaded.step(&tunnel(tick)), hashes[tick as usize]);
    }
}

#[test]
fn ground_that_is_too_hard_says_so() {
    let config = DigConfig { chunks: 3 };
    let mut session = Session::<Dig>::new(config, 7, 60).unwrap();
    for tick in 0..THROUGH {
        session.step(&tunnel(tick));
    }
    let state = session.state();
    assert!(state.too_hard && state.ground.edited_chunks() <= 3);
    assert!(state.eye.z > Fx::ZERO, "stuck in the hill");
}
