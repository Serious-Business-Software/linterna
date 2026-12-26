//! Saves as files, in the engine's own format, so one moves between a computer and a device.

use crate::device::Files;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::RefCell;
use game::save::SaveStore;

/// The save slots of a game in a device's files: `save-<slot>.json`. A save is written in full under another name first
/// and then given its own, so a loss of power leaves the old one or the new one.
pub struct FileStore<'a> {
    files: RefCell<&'a mut dyn Files>,
}

const WHOLE: &str = ".json";
const PART: &str = ".tmp";

fn name(slot: &str, end: &str) -> String {
    format!("save-{slot}{end}")
}

fn slot<'n>(name: &'n str, end: &str) -> Option<&'n str> {
    name.strip_prefix("save-")?.strip_suffix(end)
}

impl<'a> FileStore<'a> {
    pub fn new(files: &'a mut dyn Files) -> FileStore<'a> {
        let files = RefCell::new(files);
        FileStore { files }
    }

    /// Removes what a loss of power left half written.
    pub fn tidy(&mut self) -> Result<(), String> {
        let files = self.files.get_mut();
        for left in files.list()?.iter().filter(|n| slot(n, PART).is_some()) {
            files.remove(left)?;
        }
        Ok(())
    }
}

impl SaveStore for FileStore<'_> {
    fn read(&self, slot: &str) -> Result<Option<String>, String> {
        let bytes = self.files.borrow_mut().read(&name(slot, WHOLE))?;
        let text = bytes.map(String::from_utf8).transpose();
        text.map_err(|_| "the file is not text".to_string())
    }

    fn write(&mut self, slot: &str, text: &str) -> Result<(), String> {
        let files = self.files.get_mut();
        let part = name(slot, PART);
        let done = files.write(&part, text.as_bytes());
        let done = done.and_then(|()| files.rename(&part, &name(slot, WHOLE)));
        if done.is_err() {
            // A full disk needs the room back; if this fails too, `tidy` finds it at the next start.
            let _ = files.remove(&part);
        }
        done
    }

    fn remove(&mut self, slot: &str) -> Result<bool, String> {
        self.files.get_mut().remove(&name(slot, WHOLE))
    }

    fn slots(&self) -> Result<Vec<String>, String> {
        let names = self.files.borrow_mut().list()?;
        let slots = names.iter().filter_map(|n| slot(n, WHOLE));
        Ok(slots.map(String::from).collect())
    }
}
