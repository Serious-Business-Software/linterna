//! Adapter from battery-backed [`Sram`] slot bytes to [`game::save::SaveStore`].

use crate::device::Sram;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::RefCell;
use game::save::SaveStore;

/// Exposes a device's [`Sram`] as a Linterna [`SaveStore`].
pub struct SramStore<'a> {
    sram: RefCell<&'a mut dyn Sram>,
}

impl<'a> SramStore<'a> {
    pub fn new(sram: &'a mut dyn Sram) -> SramStore<'a> {
        SramStore {
            sram: RefCell::new(sram),
        }
    }
}

impl SaveStore for SramStore<'_> {
    fn read(&self, slot: &str) -> Result<Option<String>, String> {
        let bytes = self.sram.borrow_mut().read(slot)?;
        bytes
            .map(String::from_utf8)
            .transpose()
            .map_err(|_| "corrupt UTF-8 in SRAM save slot".to_string())
    }

    fn write(&mut self, slot: &str, text: &str) -> Result<(), String> {
        self.sram.get_mut().write(slot, text.as_bytes())
    }

    fn remove(&mut self, slot: &str) -> Result<bool, String> {
        self.sram.get_mut().remove(slot)
    }

    fn slots(&self) -> Result<Vec<String>, String> {
        self.sram.borrow_mut().list()
    }
}
