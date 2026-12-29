//! The burrow sample: a scripted player digs into the hill and stands in it, the crates fall in, and all of it replays,
//! saves, rewinds and plays online.

use linterna::d3::SpatialWorld3d;
use linterna::game::replay::verify;
use linterna::physics3d::Body3dId;
use linterna::prelude::*;
use linterna::saves::SaveFile;
use netplay::conformance::MatchHarness;
use netplay::peer::{JoinRole, LinkCaps, Peer, RoomMember};
use netplay::sim::LinkModel;
use netplay::start::{DEFAULT_CHECKSUM_EVERY, DEFAULT_PREDICTION, DelayPolicy, HostSetup};
use netplay::{InputScript, PeerId, SlotInput, sync_test};
use samples::burrow::{Burrow, BurrowConfig, BurrowState, ON, OPEN, UNDER, script};

fn fresh() -> Session<Burrow> {
    Session::<Burrow>::new(BurrowConfig::default(), 7, 60).unwrap()
}

fn after(ticks: u32) -> Session<Burrow> {
    let mut session = fresh();
    for tick in 0..ticks {
        session.step(&script(tick));
    }
    session
}

/// Where a body is, in millimetres.
fn place(state: &BurrowState, body: Body3dId) -> [i32; 3] {
    let pose = state.world.body_state(body).unwrap().pose;
    let at = WorldPos3::ORIGIN.delta_to(pose.position);
    [at.x, at.y, at.z].map(|v| (i64::from(v.raw()) * 1000 / 65536) as i32)
}

#[test]
fn a_player_stands_in_the_tunnel_and_the_crates_fall_in() {
    let mut session = after(UNDER);
    let state = session.state();
    let digger = &state.diggers[0];
    let up = |y| digger.place().add(Vec3Fx::new(Fx::ZERO, y, Fx::ZERO));
    assert!(digger.walk.grounded, "on the floor of the tunnel");
    // Air around the head, ground above it, and the crates on top of the hill.
    assert!(state.ground().distance(up(Fx::ONE)) > Fx::ZERO);
    assert!(state.ground().distance(up(Fx::from_int(3))) < Fx::ZERO);
    let on_top = |state: &BurrowState| {
        let high = state
            .crates
            .iter()
            .filter(|id| place(state, **id)[1] > 4800);
        high.count()
    };
    assert_eq!(on_top(state), 6);
    for tick in UNDER..ON {
        session.step(&script(tick));
        let state = session.state();
        assert!(state.diggers[0].walk.grounded, "tick {tick}");
    }
    let state = session.state();
    let fallen = |id: &&Body3dId| place(state, **id)[1] < 1500 && place(state, **id)[2] < 0;
    let fallen = state.crates.iter().filter(fallen).count();
    assert!(fallen >= 3 && on_top(state) < 4, "{fallen} fell");
}

#[test]
fn without_the_drill_the_hill_is_walked_over() {
    let mut session = fresh();
    let mut highest = Fx::ZERO;
    for tick in 0..UNDER {
        let mut inputs = script(tick);
        inputs.players[0].buttons = 0;
        session.step(&inputs);
        highest = highest.max(session.state().diggers[0].place().y);
    }
    assert!(highest > Fx::from_int(4), "{highest:?}");
}

#[test]
fn a_filled_tunnel_lifts_whoever_stands_in_it() {
    let mut session = after(120);
    let start = session.state().diggers[0].place();
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = buttons::INTERACT;
    inputs.aim[0] = Some([0, -32_767]);
    for _ in 0..60 {
        session.step(&inputs);
        assert!(session.state().diggers[0].place().y > start.y - Fx::ratio(1, 20));
    }
    for _ in 0..20 {
        session.step(&Inputs::default());
    }
    // Where they stood is ground now, and they stand on it.
    let state = session.state();
    assert!(state.ground().distance(start) < Fx::ZERO);
    assert!(state.diggers[0].walk.grounded);
    assert!(state.diggers[0].place().y > start.y + Fx::ONE);
}

#[test]
fn it_replays_rewinds_and_saves() {
    const EARLIER: u32 = OPEN + 10;
    const END: u32 = OPEN + 50;
    let mut session = fresh();
    let hashes: Vec<_> = (0..END).map(|tick| session.step(&script(tick))).collect();
    assert!(session.snapshot_bytes() > 0, "the tunnel is weighed");
    let replay = session.record();
    assert!(matches!(verify::<Burrow>(&replay), Ok(None)));

    let earlier = hashes[EARLIER as usize - 1];
    assert_eq!(session.seek(EARLIER).unwrap(), earlier);
    let text = SaveFile::of(&session, 0).unwrap().to_json();
    assert!(text.len() < 300_000, "{} bytes", text.len());
    let save = SaveFile::from_json(&text).unwrap();
    let mut loaded = save.into_session::<Burrow>(60).unwrap();
    assert_eq!(loaded.hash(), earlier);
    for tick in EARLIER..END {
        assert_eq!(loaded.step(&script(tick)), hashes[tick as usize]);
    }
}

#[test]
fn tools_see_the_ground_and_the_crates() {
    let session = after(30);
    let mut seen = SpatialWorld3d::new();
    Burrow::spatial_3d(session.state(), &mut seen);
    assert_eq!((seen.fields.len(), seen.bodies.len()), (1, 10));
    assert!(seen.fields[0].1 == *session.state().ground());
}

#[test]
fn going_back_a_few_ticks_changes_nothing() {
    let config = serde_json::to_value(BurrowConfig::default()).unwrap();
    let inputs = InputScript::new(5);
    sync_test::<Burrow>(config, 7, 90, 3, &inputs).unwrap();
}

/// What a peer does: the first digs as in the script, a good deal later into it, and the second digs down beside them.
fn does(slot: usize, tick: u32) -> SlotInput {
    let mut inputs = script(tick);
    if slot == 1 {
        inputs.aim[0] = (20..50).contains(&tick).then_some([0, -32_767]);
        inputs.players[0].axis = [0, (tick % 40 < 20).into()];
        inputs.players[0].buttons = match tick % 90 {
            0..60 => buttons::ACTION,
            60..75 => buttons::INTERACT,
            _ => buttons::SECONDARY,
        };
    }
    SlotInput {
        player: inputs.players[0],
        aim: inputs.aim[0],
        ..SlotInput::default()
    }
}

#[test]
fn two_peers_that_lose_packets_dig_the_same_hill() {
    const TICKS: u32 = 300;
    let (match_id, host, guest) = (0x51, PeerId(1), PeerId(2));
    let member = |peer, name: &str| RoomMember {
        peer,
        name: name.into(),
        slots: 1,
        links: LinkCaps::RELAY_ONLY,
    };
    let members = [member(host, "host"), member(guest, "guest")];
    let setup = HostSetup {
        config: serde_json::to_value(BurrowConfig::default()).unwrap(),
        seed: 7,
        launch: None,
        delay: DelayPolicy::Fixed(2),
        prediction: DEFAULT_PREDICTION,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        netplay: Burrow::NETPLAY,
        random: Box::new(|| 0x1234_5678_9ABC_DEF0),
    };
    let mut net = MatchHarness::new(9, match_id);
    net.sim_mut().set_default_model(LinkModel {
        latency_ms: 50,
        jitter_ms: 15,
        loss_per_mille: 50,
        reorder_per_mille: 20,
        ..LinkModel::default()
    });
    let first = Peer::<Burrow>::host(setup, match_id, host, &[(host, 1), (guest, 1)]).unwrap();
    net.add_peer(first);
    net.add_peer(Peer::<Burrow>::join(
        match_id,
        host,
        guest,
        JoinRole::Start,
        &members,
    ));
    net.set_script(host, |tick| vec![does(0, tick)]);
    net.set_script(guest, |tick| vec![does(1, tick)]);
    net.run_until_confirmed(TICKS, 60_000);

    let (a, b) = (net.record(host).unwrap(), net.record(guest).unwrap());
    let common = a.hashes.len().min(b.hashes.len());
    assert!(common >= TICKS as usize, "{common}");
    assert_eq!(a.hashes[..common], b.hashes[..common]);
    // The same as alone, without a network.
    let mut plain = fresh();
    for (inputs, hash) in a.inputs.iter().zip(&a.hashes) {
        assert_eq!(plain.step(inputs).to_hex(), *hash);
    }
    assert!(plain.state().ground().edited_chunks() > 8);
}
