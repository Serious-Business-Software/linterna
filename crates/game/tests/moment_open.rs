//! Opening moments (ML-3): a link to a session's moment opens at exactly that tick and state, verification tells a
//! run that reaches its claimed hash from one that does not, and runs too large for a link go to the store.

mod toy;

use fixed::StateHash;
use game::launch::LaunchContext;
use game::moment::{
    MomentError, MomentLink, MomentRun, MomentSource, ReplayStore, SameOrigin, Verdict, link, open,
    reference_for, run_of,
};
use game::session::Session;
use game::{Inputs, PlayerInput, buttons};
use std::collections::BTreeMap;
use toy::{Toy, ToyConfig};

fn input_at(t: u32) -> Inputs {
    let mut i = Inputs::default();
    i.players[0] = PlayerInput {
        axis: [((t / 9) % 3) as i8 - 1, ((t / 13) % 3) as i8 - 1],
        buttons: if (t / 5).is_multiple_of(4) {
            buttons::ACTION
        } else {
            0
        },
    };
    i
}

fn played(ticks: u32) -> Session<Toy> {
    let mut s = Session::<Toy>::new(ToyConfig { start: 2 }, 17, 30).unwrap();
    for t in 0..ticks {
        s.step(&input_at(t));
    }
    s
}

#[derive(Default)]
struct Memory(BTreeMap<String, String>);

impl ReplayStore for Memory {
    fn locate(&self, reference: &str) -> Result<String, MomentError> {
        Ok(format!("mem:{reference}"))
    }
    fn keep(&mut self, reference: &str, run_json: &str) -> Result<(), MomentError> {
        self.0.insert(reference.into(), run_json.into());
        Ok(())
    }
}

#[test]
fn a_link_opens_at_the_exact_tick_and_state() {
    let session = played(300);
    let (run, end) = run_of(&session).unwrap();
    assert_eq!(end, session.hash());
    let text = link(
        &run,
        120,
        end,
        &mut SameOrigin {
            prefix: "replays/".into(),
        },
    )
    .unwrap();
    let parsed = MomentLink::parse(&text).unwrap();
    let MomentSource::Run(run) = parsed.source else {
        panic!("expected an inline run");
    };
    let fresh = played(120);
    for verify in [true, false] {
        let mut opened = open::<Toy>(&run, parsed.tick, parsed.end, verify).unwrap();
        assert_eq!(opened.session.tick_index(), 120);
        assert_eq!(opened.session.hash(), fresh.hash());
        assert_eq!(
            opened.verdict,
            if verify {
                Verdict::Valid
            } else {
                Verdict::Unchecked
            }
        );
        if verify {
            // The recorded future is still there to play on to.
            assert_eq!(opened.session.seek(300).unwrap(), end);
        }
    }
}

#[test]
fn a_run_that_misses_its_claimed_hash_is_invalid() {
    let session = played(200);
    let (run, end) = run_of(&session).unwrap();
    let claimed = StateHash::from_hex("0123456789abcdef").unwrap();
    let opened = open::<Toy>(&run, 50, claimed, true).unwrap();
    assert_eq!(opened.verdict, Verdict::Invalid { actual: end });
    assert_eq!(opened.session.hash(), played(50).hash());
    let mut tampered = run.clone();
    tampered.inputs[10].players[0].buttons ^= buttons::ACTION;
    let opened = open::<Toy>(&tampered, 0, end, true).unwrap();
    assert!(matches!(opened.verdict, Verdict::Invalid { .. }));
}

#[test]
fn moments_from_elsewhere_are_refused() {
    let (run, end) = run_of(&played(20)).unwrap();
    assert!(matches!(
        open::<Toy>(&run, 21, end, false),
        Err(MomentError::PastEnd { tick: 21, last: 20 })
    ));
    let other = MomentRun {
        game: "pong".into(),
        ..run.clone()
    };
    assert!(open::<Toy>(&other, 0, end, false).is_err());
    let bad_config = MomentRun {
        config: serde_json::json!({"start": -1}),
        ..run
    };
    assert!(open::<Toy>(&bad_config, 0, end, false).is_err());
}

#[test]
fn edited_sessions_have_no_moment_and_empty_ones_do() {
    let mut edited = played(10);
    edited.with_state(|s| s.counter = 99);
    assert!(run_of(&edited).is_err());
    let empty = played(0);
    let (run, end) = run_of(&empty).unwrap();
    assert!(run.inputs.is_empty());
    assert_eq!(end, empty.hash());
}

fn noisy(ticks: u32) -> MomentRun {
    let mut seed = 0x5eed_u64;
    let inputs = (0..ticks)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let mut i = Inputs::default();
            i.players[0].buttons = seed as u16;
            i
        })
        .collect();
    MomentRun {
        game: "toy".into(),
        config: serde_json::json!({"start": 2}),
        seed: 1,
        launch: None,
        inputs,
    }
}

#[test]
fn runs_too_large_for_a_link_go_to_the_store() {
    let run = noisy(5_000);
    let end = open::<Toy>(&run, 0, StateHash::default(), true)
        .map(|o| match o.verdict {
            Verdict::Invalid { actual } => actual,
            _ => unreachable!(),
        })
        .unwrap();
    let mut browser = SameOrigin {
        prefix: "replays/".into(),
    };
    assert!(matches!(
        link(&run, 5, end, &mut browser),
        Err(MomentError::Unsupported(_))
    ));
    let mut store = Memory::default();
    let text = link(&run, 5, end, &mut store).unwrap();
    let reference = reference_for(&run, end);
    let named = format!("toy-{}-5000-", end.to_hex());
    assert!(reference.starts_with(&named) && reference.ends_with(".json"));
    assert_eq!(reference.len(), named.len() + 16 + ".json".len());
    assert_eq!(
        text,
        format!("moment=1&tick=5&end={}&file={reference}", end.to_hex())
    );
    let parsed = MomentLink::parse(&text).unwrap();
    assert_eq!(parsed.source, MomentSource::File(reference.clone()));
    assert_eq!(
        browser.locate(&reference).unwrap(),
        format!("replays/{reference}")
    );
    let kept = MomentRun::from_json(&store.0[&reference]).unwrap();
    assert_eq!(kept, run);
    let opened = open::<Toy>(&kept, parsed.tick, parsed.end, true).unwrap();
    assert_eq!(opened.verdict, Verdict::Valid);
    assert_eq!(opened.session.tick_index(), 5);
    assert!(browser.locate("../x.json").is_err());
}

#[test]
fn a_run_with_a_profile_is_never_linked_or_kept() {
    let mut run = noisy(10);
    run.launch = Some(LaunchContext {
        profile: Some(serde_json::json!({"name": "someone"})),
        ..LaunchContext::default()
    });
    let end = StateHash::from_hex("00000000000000aa").unwrap();
    let mut store = Memory::default();
    assert!(matches!(
        link(&run, 3, end, &mut store),
        Err(MomentError::PersonalData)
    ));
    assert!(store.0.is_empty(), "the profile went to the store");
    let mut big = noisy(5_000);
    big.launch = run.launch.clone();
    assert!(matches!(
        link(&big, 3, end, &mut store),
        Err(MomentError::PersonalData)
    ));
    assert!(store.0.is_empty(), "the profile went to the store");
}
