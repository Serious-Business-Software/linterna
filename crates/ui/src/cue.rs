//! Presentation cues to audio (Fixed rule 20): the resolver's cues go to the host's audio player by the theme's
//! cue table, never into the simulation's events, which carry only rule 5's accepted actions.

use crate::{Theme, UiCue};

/// Where presentation cues are played: the host's audio player, or a test's list.
pub trait CueSink {
    /// Plays the sound the theme named.
    fn play(&mut self, sound: &str);
}

impl UiCue {
    /// The cue's name in a theme's cue table.
    pub fn name(self) -> &'static str {
        match self {
            UiCue::Hover(_) => "hover",
            UiCue::DragStart(_) => "drag_start",
            UiCue::DropRejected(_) => "drop_rejected",
            UiCue::Scroll(_) => "scroll",
        }
    }
}

/// Plays each cue's sound from `theme`'s cue table on `sink`, in order; a cue the table does not name is silent.
pub fn play_cues(theme: &Theme, cues: &[UiCue], sink: &mut dyn CueSink) {
    for &cue in cues {
        if let Some(sound) = theme.cue_sound(cue) {
            sink.play(sound);
        }
    }
}
