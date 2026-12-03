use physics::trace::{native_script_trace, restore_script_trace};

#[test]
fn same_profile_hashes_match_native_and_wasm() {
    let first = native_script_trace().unwrap();
    let second = native_script_trace().unwrap();
    assert_eq!(first, second);
    assert_eq!(
        first
            .iter()
            .map(|sample| sample.hash.to_hex())
            .collect::<Vec<_>>(),
        [
            "b627cc55a3ff0ded",
            "312bd0c7aa30bc08",
            "f1a6634bd216ae03",
            "c8a257f4ed138104"
        ]
    );
    assert!(first[0].sensors.is_empty());
    assert!(first[3].sensors.is_empty());
    for (tick, edge) in [
        (1, physics::SensorEdge::Enter),
        (2, physics::SensorEdge::Exit),
    ] {
        assert_eq!(
            first[tick].sensors,
            [physics::SensorEvent {
                pair: [physics::ColliderId(1), physics::ColliderId(2)],
                edge,
            }]
        );
    }
    let checkpoint = &first[0].checkpoint;
    assert_eq!(restore_script_trace(checkpoint).unwrap(), first[1..]);
    let mut damaged = checkpoint.clone();
    damaged.pop();
    assert!(restore_script_trace(&damaged).is_err());
}
