//! Browser rumble is best effort: it targets a connected pad and never changes input.

use runtime::input::{HostEvent, Rumble, RumbleError};
use web::input::{HapticPulse, PadSnapshot, PadSnapshots, haptic_pulse, haptic_target};

fn swell(low: u16, high: u16, duration_ms: u16) -> Rumble {
    Rumble {
        low,
        high,
        duration_ms,
    }
}

#[test]
fn full_magnitude_pulses_at_full_intensity() {
    assert_eq!(
        haptic_pulse(swell(u16::MAX, u16::MAX, 250)),
        Some(HapticPulse {
            intensity: 1.0,
            duration_ms: 250.0,
        })
    );
    assert_eq!(
        haptic_pulse(swell(u16::MAX, 0, 40)),
        Some(HapticPulse {
            intensity: 1.0,
            duration_ms: 40.0,
        })
    );
}

#[test]
fn the_stronger_motor_sets_the_single_intensity() {
    let expected = f64::from(32_768_u16) / f64::from(u16::MAX);
    assert_eq!(
        haptic_pulse(swell(32_768, 0, 100)),
        Some(HapticPulse {
            intensity: expected,
            duration_ms: 100.0,
        })
    );
    assert_eq!(
        haptic_pulse(swell(0, 32_768, 100)),
        Some(HapticPulse {
            intensity: expected,
            duration_ms: 100.0,
        })
    );
    assert_eq!(
        haptic_pulse(swell(0, 0, 100)),
        Some(HapticPulse {
            intensity: 0.0,
            duration_ms: 100.0,
        })
    );
}

#[test]
fn a_zero_duration_requests_a_stop() {
    assert_eq!(haptic_pulse(swell(u16::MAX, u16::MAX, 0)), None);
    assert_eq!(haptic_pulse(swell(0, 0, 0)), None);
}

#[test]
fn only_a_connected_pad_receives_output() {
    let mut pads = PadSnapshots::new();
    pads.update(&[PadSnapshot::new(4), PadSnapshot::new(8)]);
    assert_eq!(haptic_target(&pads, 4), Ok(()));
    assert_eq!(haptic_target(&pads, 8), Ok(()));
    assert_eq!(haptic_target(&pads, 5), Err(RumbleError::Disconnected));
    pads.update(&[PadSnapshot::new(8)]);
    assert_eq!(haptic_target(&pads, 4), Err(RumbleError::Disconnected));
}

#[test]
fn output_changes_nothing_in_the_device_stream() {
    let mut pads = PadSnapshots::new();
    let snapshot = PadSnapshot::new(1);
    assert_eq!(
        pads.update(&[snapshot]),
        vec![HostEvent::Device(
            runtime::input::DeviceEvent::PadConnected(1)
        )]
    );
    assert!(haptic_pulse(swell(u16::MAX, u16::MAX, 80)).is_some());
    assert_eq!(haptic_target(&pads, 1), Ok(()));
    assert!(pads.update(&[snapshot]).is_empty());
}
