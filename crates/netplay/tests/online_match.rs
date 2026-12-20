//! OP-5b: `OnlineMatch` plays a whole match through a relay (rules 2, 4, 11, 19, 28; done item 2 in-process).

use game::Game;
use game::replay::verify;
use netplay::lobby::MemoryRelay;
use netplay::online::{OnlineMatch, OnlineOptions, OnlinePhase};
use netplay::start::DelayPolicy;
use netplay::{InputScript, SlotInput};
use pong::{Pong, PongConfig};

const FRAME_MS: u64 = 16;
const FRAME_NS: u64 = 16_666_667;

fn options(name: &str, salt: u64) -> OnlineOptions {
    let mut s = salt;
    OnlineOptions {
        name: name.into(),
        config: serde_json::to_value(PongConfig::default()).unwrap(),
        seed: 5,
        delay: DelayPolicy::Fixed(2),
        random: Box::new(move || {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            s
        }),
    }
}

fn code_of<G: Game>(m: &OnlineMatch<G>) -> Option<String> {
    match m.phase() {
        OnlinePhase::Waiting { code } => Some(code.clone()),
        _ => None,
    }
}

/// Steps both members one virtual frame, the guest's inputs from slot 1 of the script and the host's from slot 0.
fn frame(
    relay: &MemoryRelay,
    now: u64,
    members: &mut [&mut OnlineMatch<Pong>],
    script: &InputScript,
) {
    relay.set_now(now);
    for (slot, m) in members.iter_mut().enumerate() {
        let mut tick = m.ticks().map_or(0, |(t, _)| t);
        m.frame(now, FRAME_NS, &mut |_: &_| {
            let input: SlotInput = script.at(tick, slot);
            tick += 1;
            vec![input]
        });
    }
}

#[test]
fn two_pong_peers_reach_the_same_confirmed_hash_through_the_memory_relay() {
    let mut relay = MemoryRelay::new(3);
    let script = InputScript::new(0x0F_0001);
    let mut host = OnlineMatch::<Pong>::host(&mut relay, options("Ada", 1)).unwrap();
    let mut now = 0;
    let mut code = None;
    for _ in 0..10 {
        now += FRAME_MS;
        frame(&relay, now, &mut [&mut host], &script);
        code = code_of(&host);
        if code.is_some() {
            break;
        }
    }
    let code = code.expect("the host is waiting with a code");
    let mut guest =
        OnlineMatch::<Pong>::join(&mut relay, &code.to_lowercase(), options("Grace", 2)).unwrap();
    let target = 600;
    for _ in 0..3_000 {
        now += FRAME_MS;
        frame(&relay, now, &mut [&mut host, &mut guest], &script);
        let done = |m: &OnlineMatch<Pong>| m.ticks().is_some_and(|(_, c)| c >= Some(target));
        if done(&host) && done(&guest) {
            break;
        }
        assert!(
            !matches!(host.phase(), OnlinePhase::Ended(_))
                && !matches!(guest.phase(), OnlinePhase::Ended(_)),
            "ended early: {:?} / {:?}",
            host.phase(),
            guest.phase()
        );
    }
    assert_eq!(*host.phase(), OnlinePhase::Playing);
    assert_eq!(host.owned_mask(), 0b01);
    assert_eq!(guest.owned_mask(), 0b10);
    let (h, g) = (host.confirmed_hash(target), guest.confirmed_hash(target));
    assert!(h.is_some(), "the host confirmed tick {target}");
    assert_eq!(h, g, "both members agree on the state after tick {target}");
    for m in [&host, &guest] {
        let replay = m.record().expect("a confirmed record");
        assert!(replay.inputs.len() as u32 >= target);
        assert_eq!(
            verify::<Pong>(&replay).unwrap(),
            None,
            "the record verifies"
        );
    }
    guest.leave();
    assert_eq!(*guest.phase(), OnlinePhase::Ended("left".into()));
}
