//! The device, as the runner sees it. Nothing here names one: an adapter turns its system's calls into these.

use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use render_mono::Frame;

/// One handheld with a one-bit display. Every call comes from [`Runner`](crate::Runner), on the thread that calls it.
pub trait Device {
    /// Microseconds since any fixed moment. It never goes back.
    fn now_micros(&mut self) -> u64;
    /// The date in milliseconds since 1970, for the date of a save; 0 when the device does not know it.
    fn unix_millis(&mut self) -> u64;
    /// The buttons held now, and those pressed since the last call even if they were let go again.
    fn buttons(&mut self) -> Buttons;
    /// The crank now, or `None` on a device without one.
    fn crank(&mut self) -> Option<CrankReading>;
    /// Puts these rows of `frame` on the display. The others are as they were shown last.
    fn show(&mut self, frame: &Frame, rows: RowSpans);
    /// Where saves are kept.
    fn files(&mut self) -> &mut dyn Files;
    /// Writes a line for whoever makes the game.
    fn log(&mut self, line: &str);
}

/// A flat folder of small files that belongs to the game. An error is a few words for the log.
pub trait Files {
    /// The whole file, or `None` when there is none of that name.
    fn read(&mut self, name: &str) -> Result<Option<Vec<u8>>, String>;
    /// Writes a whole file, replacing one of that name. It may be cut short by a loss of power; `rename` may not.
    fn write(&mut self, name: &str, bytes: &[u8]) -> Result<(), String>;
    /// Gives a file another name, replacing a file that has it.
    fn rename(&mut self, from: &str, to: &str) -> Result<(), String>;
    /// Deletes a file; `false` when there was none.
    fn remove(&mut self, name: &str) -> Result<bool, String>;
    /// The names of all files, in any order.
    fn list(&mut self) -> Result<Vec<String>, String>;
}

/// The bits of [`Buttons`].
pub mod keys {
    pub const LEFT: u8 = 1;
    pub const RIGHT: u8 = 2;
    pub const UP: u8 = 4;
    pub const DOWN: u8 = 8;
    /// `buttons::ACTION` in the game.
    pub const A: u8 = 16;
    /// `buttons::SECONDARY` in the game.
    pub const B: u8 = 32;
    /// `buttons::START` in the game. Many devices keep theirs for the system.
    pub const MENU: u8 = 64;
}

/// Buttons as bits of [`keys`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Buttons {
    pub held: u8,
    pub pressed: u8,
}

/// The crank as the device reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CrankReading {
    /// In hundredths of a degree: 0 is straight up, and it grows clockwise. Any whole turns are taken off.
    pub angle: u32,
    /// Folded away in the case.
    pub docked: bool,
}

/// The rows that changed, as runs from the top down.
#[derive(Clone, Debug)]
pub struct RowSpans<'a> {
    changed: &'a [bool],
    at: usize,
}

impl<'a> RowSpans<'a> {
    /// The runs of `true` in `changed`, which has one entry for each row.
    pub fn new(changed: &'a [bool]) -> RowSpans<'a> {
        RowSpans { changed, at: 0 }
    }
}

impl Iterator for RowSpans<'_> {
    type Item = Range<u16>;

    fn next(&mut self) -> Option<Range<u16>> {
        let rest = self.changed.get(self.at..)?;
        let start = self.at + rest.iter().position(|row| *row)?;
        let run = self.changed[start..].iter().take_while(|row| **row).count();
        self.at = start + run;
        Some(start as u16..self.at as u16)
    }
}
