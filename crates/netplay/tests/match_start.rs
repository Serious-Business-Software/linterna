//! Rollback netcode rules 2, 4 and 18: MatchStart, DelayPolicy, HostSetup and Fingerprint validation and serde.

use fixed::StateHash;
use game::Netplay;
use netplay::{DelayPolicy, Fingerprint, HostSetup, MatchStart, NetError, PeerId, Roster};
use serde_json::{Value, json};

fn sample_start() -> MatchStart {
    let host = PeerId(1);
    let guest = PeerId(2);
    let roster = Roster::start(host, &[(host, 1), (guest, 1)]).unwrap();
    MatchStart {
        match_id: 0x0123_4567_89ab_cdef,
        game: "pong".to_string(),
        config: json!({ "win_score": 7 }),
        seed: 42,
        launch: None,
        roster,
        input_delay: 2,
        prediction: 8,
        checksum_every: 30,
        fingerprint: Fingerprint(StateHash {
            a: 0x1234_5678,
            b: 0x9abc_def0,
        }),
        protocol: 1,
    }
}

#[test]
fn match_start_round_trips_and_validates_bounds() {
    let start = sample_start();
    assert_eq!(start.validate(), Ok(()));
    assert_eq!(start.fingerprint.to_hex(), "123456789abcdef0");
    assert_eq!(
        Fingerprint::from_hex("123456789abcdef0"),
        Some(start.fingerprint)
    );
    assert_eq!(Fingerprint::from_hex("short"), None);

    let json_text = serde_json::to_string(&start).unwrap();
    let reparsed: MatchStart = serde_json::from_str(&json_text).unwrap();
    assert_eq!(reparsed, start);

    // Unknown field is rejected by deny_unknown_fields.
    let mut extra: Value = serde_json::from_str(&json_text).unwrap();
    extra
        .as_object_mut()
        .unwrap()
        .insert("unknown".into(), Value::Bool(true));
    assert!(serde_json::from_value::<MatchStart>(extra).is_err());

    // Bad fingerprint hex fails deserialization.
    let mut bad_fp: Value = serde_json::from_str(&json_text).unwrap();
    bad_fp
        .as_object_mut()
        .unwrap()
        .insert("fingerprint".into(), Value::String("not-hex".into()));
    assert!(serde_json::from_value::<MatchStart>(bad_fp).is_err());

    // Bounds from rules 2 and 4: D <= 8, P <= 16, D + P >= 1, checksum_every in 1..=600.
    // Both validate() and untrusted JSON deserialization reject every out-of-bounds configuration.
    let mut both_zero = sample_start();
    both_zero.input_delay = 0;
    both_zero.prediction = 0;
    assert!(matches!(both_zero.validate(), Err(NetError::Config(_))));
    assert!(
        serde_json::from_str::<MatchStart>(&serde_json::to_string(&both_zero).unwrap()).is_err()
    );

    let mut delay_too_high = sample_start();
    delay_too_high.input_delay = 9;
    assert!(matches!(
        delay_too_high.validate(),
        Err(NetError::Config(_))
    ));
    assert!(
        serde_json::from_str::<MatchStart>(&serde_json::to_string(&delay_too_high).unwrap())
            .is_err()
    );

    let mut pred_too_high = sample_start();
    pred_too_high.prediction = 17;
    assert!(matches!(pred_too_high.validate(), Err(NetError::Config(_))));
    assert!(
        serde_json::from_str::<MatchStart>(&serde_json::to_string(&pred_too_high).unwrap())
            .is_err()
    );

    let mut checksum_zero = sample_start();
    checksum_zero.checksum_every = 0;
    assert!(matches!(checksum_zero.validate(), Err(NetError::Config(_))));
    assert!(
        serde_json::from_str::<MatchStart>(&serde_json::to_string(&checksum_zero).unwrap())
            .is_err()
    );

    let mut checksum_high = sample_start();
    checksum_high.checksum_every = 601;
    assert!(matches!(checksum_high.validate(), Err(NetError::Config(_))));
    assert!(
        serde_json::from_str::<MatchStart>(&serde_json::to_string(&checksum_high).unwrap())
            .is_err()
    );

    // Boundary values pass: (D=0, P=1), (D=1, P=0), (D=8, P=16), checksum 1 and 600.
    let mut d0_p1 = sample_start();
    d0_p1.input_delay = 0;
    d0_p1.prediction = 1;
    d0_p1.checksum_every = 1;
    assert_eq!(d0_p1.validate(), Ok(()));

    let mut d1_p0 = sample_start();
    d1_p0.input_delay = 1;
    d1_p0.prediction = 0;
    d1_p0.checksum_every = 600;
    assert_eq!(d1_p0.validate(), Ok(()));

    let mut maxes = sample_start();
    maxes.input_delay = 8;
    maxes.prediction = 16;
    assert_eq!(maxes.validate(), Ok(()));
}

#[test]
fn delay_policy_and_host_setup_hold_match_configuration() {
    assert_eq!(DelayPolicy::default(), DelayPolicy::Fixed(2));
    let auto_json = serde_json::to_string(&DelayPolicy::Auto).unwrap();
    assert_eq!(
        serde_json::from_str::<DelayPolicy>(&auto_json).unwrap(),
        DelayPolicy::Auto
    );

    let mut counter = 10u64;
    let mut setup = HostSetup {
        config: json!({}),
        seed: 7,
        launch: None,
        delay: DelayPolicy::Auto,
        prediction: 8,
        checksum_every: 30,
        netplay: Netplay::players(2, 4).drop_in(true),
        random: Box::new(move || {
            counter += 1;
            counter
        }),
    };
    assert_eq!((setup.random)(), 11);
    assert_eq!((setup.random)(), 12);
    assert!(format!("{setup:?}").contains("HostSetup"));
}
