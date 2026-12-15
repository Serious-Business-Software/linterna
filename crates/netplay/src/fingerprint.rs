//! Fixed 120-tick game rules fingerprint (rollback netcode rule 18).
//!
//! This script and its seed must never change within a protocol version.

use crate::{Fingerprint, InputScript, NetError, merge};
use game::Game;
use game::launch::LaunchContext;
use game::session::Session;

/// Number of ticks simulated when computing a game's rules fingerprint (rule 18).
pub const FINGERPRINT_TICKS: u32 = 120;

/// Fixed seed for the fingerprint input script (ASCII `"LINTERNA"`). Never change within protocol version 1.
const FINGERPRINT_SEED: u64 = 0x4C49_4E54_4552_4E41;

/// Computes the rules [`Fingerprint`] for `G` from the agreed `config`, `seed` and `launch` context (rule 18).
///
/// Runs `G` for [`FINGERPRINT_TICKS`] (120) ticks on the fixed four-slot script (exercising axes, buttons, aim and a
/// pointer across all four slots with `present = 0b1111`), and returns the final [`fixed::StateHash`].
pub fn fingerprint<G: Game>(
    config: serde_json::Value,
    seed: u32,
    launch: Option<LaunchContext>,
) -> Result<Fingerprint, NetError> {
    let mut session = Session::<G>::from_json_launched(config, seed, launch, u32::MAX)
        .map_err(|e| NetError::Config(e.to_string()))?;
    let script = InputScript::new(FINGERPRINT_SEED);
    for tick in 0..FINGERPRINT_TICKS {
        let slots = script.slots_at(tick);
        let (merged, _) = merge(&slots, 0b1111);
        session.step(&merged);
    }
    Ok(Fingerprint(session.hash()))
}
