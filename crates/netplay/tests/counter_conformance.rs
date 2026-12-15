//! Conformance test games Counter (with SaveGame), PlainCounter and CounterDrift, and pinned Counter fingerprint.

use game::save::SaveFile;
use game::session::Session;
use game::{Game, Inputs, NetInputs, PlayerInput, buttons};
use netplay::conformance::{Counter, CounterDrift, DEFAULT_DRIFT_TICK, PlainCounter};
use netplay::{Fingerprint, InputScript, fingerprint, merge};
use serde_json::json;

#[test]
fn counter_games_share_rules_save_and_drift_at_configured_tick() {
    assert_eq!(Counter::NAME, "counter");
    assert_eq!(PlainCounter::NAME, "counter");
    assert_eq!(CounterDrift::NAME, "counter");
    assert!(Counter::NETPLAY.is_on());
    assert!(Counter::NETPLAY.allows_drop_in());
    assert_eq!(DEFAULT_DRIFT_TICK, 500);

    let mut c1 = Session::<Counter>::new(None, 7, 16).unwrap();
    let mut c2 = Session::<Counter>::new(None, 7, 16).unwrap();
    let mut plain = Session::<PlainCounter>::new(None, 7, 16).unwrap();
    let mut drift = Session::<CounterDrift>::new(Some(10), 7, 16).unwrap();

    let script = InputScript::new(99);
    for t in 0..15u32 {
        let slots = script.slots_at(t);
        let (merged, _) = merge(&slots, 0b1111);
        let h_c1 = c1.step(&merged);
        let h_plain = plain.step(&merged);
        let h_drift = drift.step(&merged);
        assert_eq!(h_c1, h_plain);
        if t < 10 {
            assert_eq!(h_c1, h_drift);
        } else {
            assert_ne!(h_c1, h_drift);
        }
        let non_idle = (0..4)
            .filter(|&s| {
                merged.players[s] != PlayerInput::default()
                    || merged.aim[s].is_some()
                    || merged.pointer(s).is_some()
            })
            .count();
        assert_eq!(c1.events().len(), non_idle);

        let mut alt = merged;
        if let Some(net) = alt.net.as_mut() {
            net.present = 0b0011;
        }
        let h_c2 = c2.step(&alt);
        if t == 0 {
            assert_ne!(h_c1, h_c2);
        }
    }

    // Counter implements SaveGame cleanly.
    let save = SaveFile::of(&c1, 1000).unwrap();
    let mut loaded = save.into_session::<Counter>(16).unwrap();
    let mut step_in = Inputs::default();
    step_in.players[0].buttons = buttons::ACTION;
    step_in.net = Some(NetInputs {
        present: 0b0001,
        ui_player: 0,
        pointers: [None; 4],
    });
    assert_eq!(c1.step(&step_in), loaded.step(&step_in));
}

#[test]
fn counter_and_counter_drift_share_pinned_fingerprint() {
    let fp_counter = fingerprint::<Counter>(json!(null), 1, None).unwrap();
    let fp_plain = fingerprint::<PlainCounter>(json!(null), 1, None).unwrap();
    let fp_drift = fingerprint::<CounterDrift>(json!(null), 1, None).unwrap();
    assert_eq!(fp_counter, fp_plain);
    assert_eq!(
        fp_counter, fp_drift,
        "Counter and CounterDrift must have equal fingerprints on default config"
    );

    // Drifting inside the 120-tick fingerprint window changes the fingerprint.
    let fp_early_drift = fingerprint::<CounterDrift>(json!(50u32), 1, None).unwrap();
    assert_ne!(fp_counter, fp_early_drift);

    // Pinned fingerprint of Counter's default config at seed 1 so any script change is visible.
    let pinned = Fingerprint::from_hex("ca1cbae928d54192").unwrap();
    assert_eq!(fp_counter, pinned);
}
