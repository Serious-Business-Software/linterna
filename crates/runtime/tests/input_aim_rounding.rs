//! Recorded aim rounds to the nearest step, clamps each component on its own, and has one canonical form.

#[allow(dead_code)]
mod input_fixture;
#[allow(dead_code)]
mod input_resolver;
#[allow(dead_code)]
mod input_script;

use game::Inputs;
use input_fixture::fixture;
use runtime::input::{DeviceEvent as D, HostEvent as H, PadAxis};

#[test]
fn aim_rounds_to_nearest_and_clamps_per_component() {
    let mut input = fixture();
    input.live.ingest(&[H::Device(D::PadConnected(8))]);
    // 0.7 * 32767 = 22936.9: rounding gives 22937, truncation would give 22936.
    for (x, y, expected) in [
        (0.7, 0., Some([22937, 0])),
        (-0.7, 0.7, Some([-22937, 22937])),
        (1., -1., Some([i16::MAX, -i16::MAX])),
        (4., -2., Some([i16::MAX, -i16::MAX])),
    ] {
        let sampled = input.tick(&[
            H::Device(D::PadAxis(8, PadAxis::RightX, x)),
            H::Device(D::PadAxis(8, PadAxis::RightY, y)),
        ]);
        assert_eq!(sampled.aim(0), expected, "stick ({x}, {y})");
    }
}

#[test]
fn recorded_aim_has_one_canonical_form() {
    let raw = Inputs {
        aim: [
            Some([0, 0]),
            Some([i16::MIN, 5]),
            Some([-i16::MAX, i16::MIN]),
            None,
        ],
        ..Inputs::default()
    };
    let canonical = raw.clamped();
    assert_eq!(
        canonical.aim,
        [
            None,
            Some([-i16::MAX, 5]),
            Some([-i16::MAX, -i16::MAX]),
            None
        ]
    );
    assert_eq!(canonical.clamped(), canonical);
    let centred = Inputs {
        aim: [Some([0, 0]), None, None, None],
        ..Inputs::default()
    };
    assert_eq!(
        serde_json::to_string(&centred.clamped()).unwrap(),
        serde_json::to_string(&Inputs::default()).unwrap()
    );
}
