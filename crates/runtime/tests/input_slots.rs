//! Scripted registrations for binding resolution, focus, and pad slots.

#[allow(dead_code)]
mod input_fixture;
#[allow(dead_code)]
mod input_resolver;
mod input_slots_cases;

use input_fixture::fixture;
use input_slots_cases::{disconnect_cases, focus_cases, pad_cases};

#[test]
fn two_pads_drive_two_players() {
    pad_cases(&mut fixture());
}

#[test]
fn disconnect_releases_only_its_slot() {
    disconnect_cases(&mut fixture());
}

#[test]
fn focus_loss_drops_held_controls() {
    focus_cases(&mut fixture());
}
