//! Who says what. Every line is fixed data in the code, so its length (which decides what a press of Action does)
//! is the same in every replay.

/// Who speaks a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speaker {
    Bram,
    Ivy,
}

impl Speaker {
    /// The name shown above the line.
    pub fn name(self) -> &'static str {
        match self {
            Speaker::Bram => "Uncle Bram",
            Speaker::Ivy => "Ivy",
        }
    }
}

/// One line of dialogue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub speaker: Speaker,
    pub text: &'static str,
}

const fn line(speaker: Speaker, text: &'static str) -> Line {
    Line { speaker, text }
}

/// Every line in the scene, by index.
pub const LINES: &[Line] = &[
    line(
        Speaker::Bram,
        "There you are, Ivy. The kettle's nearly on the boil.",
    ),
    line(Speaker::Bram, "Hear that? Right on time."),
    line(
        Speaker::Bram,
        "Be a dear and fetch the biscuit tin from the parlour. Middle shelf of the bookcase.",
    ),
    line(
        Speaker::Ivy,
        "Found it. Still rattles, so there are biscuits.",
    ),
    line(
        Speaker::Bram,
        "Lovely. Sit yourself down, the tea's poured.",
    ),
    line(Speaker::Ivy, "Same time tomorrow?"),
    line(Speaker::Bram, "Same time every day, love."),
    line(
        Speaker::Bram,
        "No tin? It's in the parlour, on the bookcase. Through the door on the right.",
    ),
];

/// Bram greets Ivy, the kettle sings, and he sends her for the tin.
pub const OPENING: &[u8] = &[0, 1, 2];
/// The line in which the kettle starts to whistle.
pub const KETTLE_LINE: u8 = 1;
/// Ivy finds the tin.
pub const TIN: &[u8] = &[3];
/// Ivy comes home with the tin; the scene ends after it.
pub const HOME: &[u8] = &[4, 5, 6];
/// Ivy comes home without the tin.
pub const NUDGE: &[u8] = &[7];
