//! Scripted registrations for rumble, replay, and recorded aim.

#[allow(dead_code)]
mod input_fixture;
mod input_recording_cases;
#[allow(dead_code)]
mod input_resolver;
#[allow(dead_code)]
mod input_script;
#[allow(dead_code)]
mod input_touch_source;

use input_fixture::{VIEWPORT, fixture};
use input_recording_cases::{RumbleDriver, aim_cases, replay_cases, rumble_cases};
use input_script::Script;
use input_touch_source::{TouchSource, touch_fixture};
use runtime::input::{HostEvent, PadId, Rumble};

impl RumbleDriver for Script {
    fn enqueue(&mut self, events: Vec<HostEvent>) {
        self.push(events);
    }

    fn take_output(&mut self) -> Vec<(PadId, Rumble)> {
        Script::take_output(self)
    }
}

#[test]
fn rumble_is_output_only() {
    rumble_cases(
        fixture,
        &mut Script::with_rumble(),
        &mut Script::new(),
        &mut Script::with_rumble(),
    );
}

#[test]
fn new_replay_ignores_live_profile() {
    replay_cases(
        &mut touch_fixture(),
        &mut TouchSource::new(VIEWPORT, VIEWPORT),
    );
}

#[test]
fn aim_stick_round_trips_and_stays_optional() {
    aim_cases(&mut fixture());
}
