//! Where the rumbles and haptics of a tick go: a player's pad, or the phone. Plain code for both hosts.

use game::Event;
use game::haptics::{Haptic, Rumble};

use super::RumbleError;

/// What the phone plays, because player one's pad did not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhoneHaptic {
    Rumble(Rumble),
    Haptic(Haptic),
}

/// Plays what a tick's `events` ask for: every rumble, then the last haptic. Each goes to `pad`, and one for player one
/// that no pad takes goes to `phone`. A haptic is player one's, and on a pad it is [`Haptic::rumble`].
pub fn play_haptics(
    events: &[Event],
    mut pad: impl FnMut(usize, super::Rumble) -> Result<(), RumbleError>,
    mut phone: impl FnMut(PhoneHaptic),
) {
    let rumbles = events
        .iter()
        .filter_map(Rumble::from_event)
        .map(|(player, rumble)| (player, rumble, PhoneHaptic::Rumble(rumble)));
    let haptic = Haptic::of_tick(events).map(|h| (0, h.rumble(), PhoneHaptic::Haptic(h)));
    for (player, rumble, on_phone) in rumbles.chain(haptic) {
        let level = u16::try_from(u32::from(rumble.strength()) * u32::from(u16::MAX) / 100)
            .unwrap_or(u16::MAX);
        let effect = super::Rumble {
            low: level,
            high: level,
            duration_ms: rumble.duration_ms(),
        };
        if pad(player as usize, effect).is_err() && player == 0 {
            phone(on_phone);
        }
    }
}
