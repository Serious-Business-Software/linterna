//! The skill presets (rule 7). A preset's values never change once released; a changed preset gets a new name
//! (`novice-2`), so old reports stay reproducible. The values are estimates from published human reaction-time and
//! motor-control ranges (DG-2b's LOG entry and `docs/goals-format.md` give the sources), not measured players.

use crate::profile::Hands;
use crate::skill::SkillProfile;
use game::buttons;

/// Every preset name, in the order the format document lists them.
pub const PRESETS: [&str; 6] = [
    "perfect",
    "expert",
    "average",
    "novice",
    "slow",
    "one_handed",
];

impl SkillProfile {
    /// The preset with this name, if there is one.
    pub fn preset(name: &str) -> Option<SkillProfile> {
        let profile = |reaction_ms, hesitation_ms, min_hold_ms, aim_error_deg, miss, hands| {
            Some(SkillProfile {
                name: name.to_string(),
                reaction_ms,
                hesitation_ms,
                min_hold_ms,
                aim_error_deg,
                press_miss_per_mille: miss,
                hands,
            })
        };
        let one_hand = Hands::One {
            buttons: buttons::ACTION | buttons::START | buttons::BACK,
            axis: true,
            one_at_a_time: true,
        };
        match name {
            "perfect" => Some(SkillProfile::perfect()),
            "expert" => profile([150, 200], 40, 50, 2, 5, Hands::Both),
            "average" => profile([200, 280], 100, 80, 5, 20, Hands::Both),
            "novice" => profile([250, 400], 250, 120, 10, 50, Hands::Both),
            "slow" => profile([400, 700], 400, 250, 15, 80, Hands::Both),
            "one_handed" => profile([220, 320], 150, 100, 8, 30, one_hand),
            _ => None,
        }
    }
}
