//! The windowed `linterna online`: the keyboard drives this member's own slot (rule 11), the title shows the room
//! code and then the match's figures, and the speculative state is drawn each frame. No game sounds online yet
//! (presenting events under rollback is `NetSession`'s job).

use game::Game;
use netplay::online::{OnlineMatch, OnlinePhase};
use netplay::{NetStatus, SlotInput, local_slots};
use runtime::game_keys::GameKeys;

/// This member's slot inputs from the keyboard: W/S (and A/D, Space, Shift) or the arrows (and Enter), whichever
/// are held, all drive the one slot this member owns.
pub fn online_inputs(keys: &GameKeys, owned_mask: u8) -> Vec<SlotInput> {
    let mut inputs = keys.inputs();
    let [p1, p2] = [inputs.players[0], inputs.players[1]];
    for axis in 0..2 {
        if p1.axis[axis] == 0 {
            inputs.players[0].axis[axis] = p2.axis[axis];
        }
    }
    inputs.players[0].buttons |= p2.buttons;
    inputs.players[1] = Default::default();
    local_slots(&inputs, owned_mask)
        .into_iter()
        .flatten()
        .collect()
}

/// The window title for `phase`: the code to read out while waiting, then tick, round trip and delay.
pub fn online_title(
    game: &str,
    phase: &OnlinePhase,
    tick: Option<u32>,
    status: Option<&NetStatus>,
) -> String {
    match phase {
        OnlinePhase::Connecting => format!("{game} online: connecting"),
        OnlinePhase::Waiting { code } => {
            let (a, b) = code.split_at(code.len().min(3));
            format!("{game} online: code {a}-{b}, waiting for the other player")
        }
        OnlinePhase::Playing => {
            let rtt = status
                .and_then(|s| s.links.values().find_map(|l| l.rtt_ms))
                .map_or("-".to_string(), |ms| format!("{ms} ms"));
            let delay = status.and_then(|s| s.input_delay).unwrap_or(0);
            let tick = tick.unwrap_or(0);
            format!("{game} online: tick {tick}, round trip {rtt}, delay {delay}")
        }
        OnlinePhase::Ended(why) => format!("{game} online: ended ({why})"),
    }
}

/// The current title of `m`.
pub fn title_of<G: Game>(m: &OnlineMatch<G>) -> String {
    let status = m.status();
    online_title(
        G::NAME,
        m.phase(),
        m.ticks().map(|(t, _)| t),
        status.as_ref(),
    )
}
