//! A handheld in memory, for tests of games and of this crate: the test holds its buttons, turns its crank and moves
//! its clock, and looks at its display.

use crate::device::{Buttons, CrankReading, Device, Files, RowSpans};
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use render_mono::Frame;

/// See the module. Its fields are what a test sets before a call and reads after it.
#[derive(Clone, Debug, Default)]
pub struct Pretend {
    /// Microseconds.
    pub clock: u64,
    /// Added to the clock on every file written or read, as a slow disk would.
    pub file_time: u64,
    pub date: u64,
    pub buttons: Buttons,
    pub crank: Option<CrankReading>,
    pub folder: Folder,
    pub log: Vec<String>,
    /// The rows of the last call to show.
    pub shown: Vec<Range<u16>>,
    /// Calls to show.
    pub shows: u32,
    /// The display: every row as it was last shown, `None` before that.
    pub display: Vec<Option<Vec<u8>>>,
}

impl Pretend {
    /// Whether a pixel of the display is white. Panics where nothing was shown yet.
    pub fn white(&self, x: u16, y: u16) -> bool {
        let row = self.display[usize::from(y)].as_ref();
        let byte = row.expect("a row that was shown")[usize::from(x / 8)];
        byte << (x % 8) & 0x80 != 0
    }

    /// Whether the display holds exactly `frame`.
    pub fn shows_all_of(&self, frame: &Frame) -> bool {
        let rows = (0..frame.size()[1]).map(|y| Some(frame.row(y)));
        rows.eq(self.display.iter().map(|row| row.as_deref()))
    }
}

/// Files in memory.
#[derive(Clone, Debug, Default)]
pub struct Folder {
    pub files: BTreeMap<String, Vec<u8>>,
    /// How many more changes work before every one fails, as on a full or a broken disk.
    pub breaks_after: Option<u32>,
    /// Calls that read or changed a file.
    pub uses: u32,
}

impl Folder {
    fn change(&mut self) -> Result<(), String> {
        self.uses += 1;
        match &mut self.breaks_after {
            Some(0) => Err("the disk is broken".into()),
            Some(left) => {
                *left -= 1;
                Ok(())
            }
            None => Ok(()),
        }
    }
}

impl Files for Folder {
    fn read(&mut self, name: &str) -> Result<Option<Vec<u8>>, String> {
        self.uses += 1;
        Ok(self.files.get(name).cloned())
    }

    /// A write that fails leaves half a file, as a loss of power does.
    fn write(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let done = self.change();
        let much = if done.is_ok() {
            bytes.len()
        } else {
            bytes.len() / 2
        };
        self.files.insert(name.into(), bytes[..much].into());
        done
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<(), String> {
        self.change()?;
        let file = self.files.remove(from).ok_or("no such file")?;
        self.files.insert(to.into(), file);
        Ok(())
    }

    fn remove(&mut self, name: &str) -> Result<bool, String> {
        self.change()?;
        Ok(self.files.remove(name).is_some())
    }

    fn list(&mut self) -> Result<Vec<String>, String> {
        Ok(self.files.keys().cloned().collect())
    }
}

impl Device for Pretend {
    fn now_micros(&mut self) -> u64 {
        self.clock + u64::from(self.folder.uses) * self.file_time
    }

    fn unix_millis(&mut self) -> u64 {
        self.date
    }

    /// `pressed` is told once, as a device does.
    fn buttons(&mut self) -> Buttons {
        let now = self.buttons;
        self.buttons.pressed = 0;
        now
    }

    fn crank(&mut self) -> Option<CrankReading> {
        self.crank
    }

    fn show(&mut self, frame: &Frame, rows: RowSpans) {
        self.display.resize(frame.size()[1].into(), None);
        self.shown = rows.collect();
        self.shows += 1;
        for y in self.shown.iter().cloned().flatten() {
            self.display[usize::from(y)] = Some(frame.row(y).to_vec());
        }
    }

    fn files(&mut self) -> &mut dyn Files {
        &mut self.folder
    }

    fn log(&mut self, line: &str) {
        self.log.push(line.into());
    }
}
