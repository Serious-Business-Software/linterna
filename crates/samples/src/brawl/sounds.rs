//! Knockabout's sound: the names of the events it emits and the sounds they play. Each event is a sound in
//! `assets/brawl/audio` named after its file, the announcer's lines starting with `ann_`. The music events switch
//! the music with a crossfade, the victory sting fades the stage music out first, and going back to the title stops
//! the crowd.

use super::fight::Cue;
use super::roster::{Brawler, Stage};

/// A brawler's own lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Intro,
    Win,
    Effort1,
    Effort2,
    Effort3,
    Hurt,
    Ko,
}

const VOICES: [[&str; 7]; 4] = [
    [
        "rook_intro",
        "rook_win",
        "rook_effort_1",
        "rook_effort_2",
        "rook_effort_3",
        "rook_hurt",
        "rook_ko",
    ],
    [
        "pip_intro",
        "pip_win",
        "pip_effort_1",
        "pip_effort_2",
        "pip_effort_3",
        "pip_hurt",
        "pip_ko",
    ],
    [
        "ember_intro",
        "ember_win",
        "ember_effort_1",
        "ember_effort_2",
        "ember_effort_3",
        "ember_hurt",
        "ember_ko",
    ],
    [
        "clank_intro",
        "clank_win",
        "clank_effort_1",
        "clank_effort_2",
        "clank_effort_3",
        "clank_hurt",
        "clank_ko",
    ],
];

pub fn voice(brawler: Brawler, line: Line) -> &'static str {
    VOICES[brawler as usize][line as usize]
}

/// The announcer calling a brawler's name, and that brawler winning.
pub fn called(brawler: Brawler) -> &'static str {
    ["ann_rook", "ann_pip", "ann_ember", "ann_clank"][brawler as usize]
}

pub fn wins(brawler: Brawler) -> &'static str {
    [
        "ann_rook_wins",
        "ann_pip_wins",
        "ann_ember_wins",
        "ann_clank_wins",
    ][brawler as usize]
}

/// The announcer calling a stage, and the stage's music.
pub fn stage(stage: Stage) -> &'static str {
    ["ann_rooftop_market", "ann_the_harbour"][stage as usize]
}

pub fn music(stage: Stage) -> &'static str {
    ["music_market", "music_harbor"][stage as usize]
}

/// The announcer's call for round `round` (from 1), or the final round.
pub fn round(round: u32, last: bool) -> &'static str {
    if last {
        "ann_final_round"
    } else if round <= 1 {
        "ann_round_one"
    } else {
        "ann_round_two"
    }
}

/// A fight's cue as a sound event.
pub fn cue(cue: Cue) -> &'static str {
    match cue {
        Cue::Whoosh { heavy: false } => "whoosh_light",
        Cue::Whoosh { heavy: true } => "whoosh_heavy",
        Cue::Punch { heavy: false } => "punch_light",
        Cue::Punch { heavy: true } => "punch_heavy",
        Cue::Effort(b, n) => voice(
            b,
            [Line::Effort1, Line::Effort2, Line::Effort3][usize::from(n.clamp(1, 3) - 1)],
        ),
        Cue::Hurt(b) => voice(b, Line::Hurt),
        Cue::Ko(b) => voice(b, Line::Ko),
        Cue::Fall => "ko_fall",
        Cue::Gasp => "crowd_gasp",
        Cue::Ratchet => "clank_ratchet",
        Cue::Time => "ann_time",
    }
}

/// Every event the game emits that is not a fight cue, a voice or a name: for the audio config's checks.
pub const OTHERS: &[&str] = &[
    "ann_knockabout",
    "ann_choose_your_brawler",
    "ann_fight",
    "ann_knockout",
    "ann_double_knockout",
    "ann_perfect",
    "bell",
    "crowd_cheer",
    "crowd_loop",
    "menu_move",
    "menu_select",
    "music_title",
    "victory",
];

/// Every sound, ready for `linterna::play(..).sounds(..)` or an `AudioPlayer`: the config in
/// `assets/brawl/audio.json` and its Ogg Vorbis files, embedded. The music and the crowd stream.
pub fn sounds() -> linterna::Sounds {
    linterna::Sounds::new(include_str!("../../assets/brawl/audio.json"))
        .file(
            "ann_choose_your_brawler",
            include_bytes!("../../assets/brawl/audio/announcer/choose_your_brawler.ogg"),
        )
        .file(
            "ann_clank",
            include_bytes!("../../assets/brawl/audio/announcer/clank.ogg"),
        )
        .file(
            "ann_clank_wins",
            include_bytes!("../../assets/brawl/audio/announcer/clank_wins.ogg"),
        )
        .file(
            "ann_double_knockout",
            include_bytes!("../../assets/brawl/audio/announcer/double_knockout.ogg"),
        )
        .file(
            "ann_ember",
            include_bytes!("../../assets/brawl/audio/announcer/ember.ogg"),
        )
        .file(
            "ann_ember_wins",
            include_bytes!("../../assets/brawl/audio/announcer/ember_wins.ogg"),
        )
        .file(
            "ann_fight",
            include_bytes!("../../assets/brawl/audio/announcer/fight.ogg"),
        )
        .file(
            "ann_final_round",
            include_bytes!("../../assets/brawl/audio/announcer/final_round.ogg"),
        )
        .file(
            "ann_knockabout",
            include_bytes!("../../assets/brawl/audio/announcer/knockabout.ogg"),
        )
        .file(
            "ann_knockout",
            include_bytes!("../../assets/brawl/audio/announcer/knockout.ogg"),
        )
        .file(
            "ann_perfect",
            include_bytes!("../../assets/brawl/audio/announcer/perfect.ogg"),
        )
        .file(
            "ann_pip",
            include_bytes!("../../assets/brawl/audio/announcer/pip.ogg"),
        )
        .file(
            "ann_pip_wins",
            include_bytes!("../../assets/brawl/audio/announcer/pip_wins.ogg"),
        )
        .file(
            "ann_rooftop_market",
            include_bytes!("../../assets/brawl/audio/announcer/rooftop_market.ogg"),
        )
        .file(
            "ann_rook",
            include_bytes!("../../assets/brawl/audio/announcer/rook.ogg"),
        )
        .file(
            "ann_rook_wins",
            include_bytes!("../../assets/brawl/audio/announcer/rook_wins.ogg"),
        )
        .file(
            "ann_round_one",
            include_bytes!("../../assets/brawl/audio/announcer/round_one.ogg"),
        )
        .file(
            "ann_round_two",
            include_bytes!("../../assets/brawl/audio/announcer/round_two.ogg"),
        )
        .file(
            "ann_the_harbour",
            include_bytes!("../../assets/brawl/audio/announcer/the_harbour.ogg"),
        )
        .file(
            "ann_time",
            include_bytes!("../../assets/brawl/audio/announcer/time.ogg"),
        )
        .file(
            "bell",
            include_bytes!("../../assets/brawl/audio/sfx/bell.ogg"),
        )
        .file(
            "clank_effort_1",
            include_bytes!("../../assets/brawl/audio/voice/clank_effort_1.ogg"),
        )
        .file(
            "clank_effort_2",
            include_bytes!("../../assets/brawl/audio/voice/clank_effort_2.ogg"),
        )
        .file(
            "clank_effort_3",
            include_bytes!("../../assets/brawl/audio/voice/clank_effort_3.ogg"),
        )
        .file(
            "clank_hurt",
            include_bytes!("../../assets/brawl/audio/voice/clank_hurt.ogg"),
        )
        .file(
            "clank_intro",
            include_bytes!("../../assets/brawl/audio/voice/clank_intro.ogg"),
        )
        .file(
            "clank_ko",
            include_bytes!("../../assets/brawl/audio/voice/clank_ko.ogg"),
        )
        .file(
            "clank_ratchet",
            include_bytes!("../../assets/brawl/audio/sfx/clank_ratchet.ogg"),
        )
        .file(
            "clank_win",
            include_bytes!("../../assets/brawl/audio/voice/clank_win.ogg"),
        )
        .file(
            "crowd_cheer",
            include_bytes!("../../assets/brawl/audio/sfx/crowd_cheer.ogg"),
        )
        .file(
            "crowd_gasp",
            include_bytes!("../../assets/brawl/audio/sfx/crowd_gasp.ogg"),
        )
        .file(
            "crowd_loop",
            include_bytes!("../../assets/brawl/audio/sfx/crowd_loop.ogg"),
        )
        .file(
            "ember_effort_1",
            include_bytes!("../../assets/brawl/audio/voice/ember_effort_1.ogg"),
        )
        .file(
            "ember_effort_2",
            include_bytes!("../../assets/brawl/audio/voice/ember_effort_2.ogg"),
        )
        .file(
            "ember_effort_3",
            include_bytes!("../../assets/brawl/audio/voice/ember_effort_3.ogg"),
        )
        .file(
            "ember_hurt",
            include_bytes!("../../assets/brawl/audio/voice/ember_hurt.ogg"),
        )
        .file(
            "ember_intro",
            include_bytes!("../../assets/brawl/audio/voice/ember_intro.ogg"),
        )
        .file(
            "ember_ko",
            include_bytes!("../../assets/brawl/audio/voice/ember_ko.ogg"),
        )
        .file(
            "ember_win",
            include_bytes!("../../assets/brawl/audio/voice/ember_win.ogg"),
        )
        .file(
            "ko_fall",
            include_bytes!("../../assets/brawl/audio/sfx/ko_fall.ogg"),
        )
        .file(
            "menu_move",
            include_bytes!("../../assets/brawl/audio/sfx/menu_move.ogg"),
        )
        .file(
            "menu_select",
            include_bytes!("../../assets/brawl/audio/sfx/menu_select.ogg"),
        )
        .file(
            "music_harbor",
            include_bytes!("../../assets/brawl/audio/music/harbor.ogg"),
        )
        .file(
            "music_market",
            include_bytes!("../../assets/brawl/audio/music/market.ogg"),
        )
        .file(
            "music_title",
            include_bytes!("../../assets/brawl/audio/music/title.ogg"),
        )
        .file(
            "pip_effort_1",
            include_bytes!("../../assets/brawl/audio/voice/pip_effort_1.ogg"),
        )
        .file(
            "pip_effort_2",
            include_bytes!("../../assets/brawl/audio/voice/pip_effort_2.ogg"),
        )
        .file(
            "pip_effort_3",
            include_bytes!("../../assets/brawl/audio/voice/pip_effort_3.ogg"),
        )
        .file(
            "pip_hurt",
            include_bytes!("../../assets/brawl/audio/voice/pip_hurt.ogg"),
        )
        .file(
            "pip_intro",
            include_bytes!("../../assets/brawl/audio/voice/pip_intro.ogg"),
        )
        .file(
            "pip_ko",
            include_bytes!("../../assets/brawl/audio/voice/pip_ko.ogg"),
        )
        .file(
            "pip_win",
            include_bytes!("../../assets/brawl/audio/voice/pip_win.ogg"),
        )
        .file(
            "punch_heavy",
            include_bytes!("../../assets/brawl/audio/sfx/punch_heavy.ogg"),
        )
        .file(
            "punch_light",
            include_bytes!("../../assets/brawl/audio/sfx/punch_light.ogg"),
        )
        .file(
            "rook_effort_1",
            include_bytes!("../../assets/brawl/audio/voice/rook_effort_1.ogg"),
        )
        .file(
            "rook_effort_2",
            include_bytes!("../../assets/brawl/audio/voice/rook_effort_2.ogg"),
        )
        .file(
            "rook_effort_3",
            include_bytes!("../../assets/brawl/audio/voice/rook_effort_3.ogg"),
        )
        .file(
            "rook_hurt",
            include_bytes!("../../assets/brawl/audio/voice/rook_hurt.ogg"),
        )
        .file(
            "rook_intro",
            include_bytes!("../../assets/brawl/audio/voice/rook_intro.ogg"),
        )
        .file(
            "rook_ko",
            include_bytes!("../../assets/brawl/audio/voice/rook_ko.ogg"),
        )
        .file(
            "rook_win",
            include_bytes!("../../assets/brawl/audio/voice/rook_win.ogg"),
        )
        .file(
            "victory",
            include_bytes!("../../assets/brawl/audio/music/victory.ogg"),
        )
        .file(
            "whoosh_heavy",
            include_bytes!("../../assets/brawl/audio/sfx/whoosh_heavy.ogg"),
        )
        .file(
            "whoosh_light",
            include_bytes!("../../assets/brawl/audio/sfx/whoosh_light.ogg"),
        )
}
