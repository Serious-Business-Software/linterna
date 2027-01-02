//! An in-memory Game Boy device for deterministic unit and integration tests.

use crate::device::{Buttons, Device, Sram};
use crate::ppu::{PaletteKind, PpuState, render_rgba};
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

/// In-memory battery-backed SRAM slot map (`BTreeMap` for deterministic ordering).
#[derive(Clone, Debug, Default)]
pub struct MemorySram {
    pub slots: BTreeMap<String, Vec<u8>>,
    pub fail_writes: bool,
}

impl Sram for MemorySram {
    fn read(&mut self, slot: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.slots.get(slot).cloned())
    }

    fn write(&mut self, slot: &str, bytes: &[u8]) -> Result<(), String> {
        if self.fail_writes {
            return Err("SRAM write fault".into());
        }
        self.slots.insert(slot.into(), bytes.to_vec());
        Ok(())
    }

    fn remove(&mut self, slot: &str) -> Result<bool, String> {
        Ok(self.slots.remove(slot).is_some())
    }

    fn list(&mut self) -> Result<Vec<String>, String> {
        Ok(self.slots.keys().cloned().collect())
    }
}

/// Scriptable in-memory Game Boy host for testing [`crate::Runner`].
#[derive(Clone, Debug, Default)]
pub struct Pretend {
    pub micros: u64,
    pub unix_ms: u64,
    pub buttons: Buttons,
    pub ppu: PpuState,
    pub sram: MemorySram,
    pub log: Vec<String>,
    pub frames_presented: u64,
}

impl Pretend {
    pub fn advance_micros(&mut self, delta: u64) {
        self.micros = self.micros.saturating_add(delta);
    }

    /// Renders the latest presented DMG PPU state into a `160x144` RGBA image buffer.
    pub fn rgba(&self, palette: PaletteKind) -> Vec<u8> {
        render_rgba(&self.ppu, palette)
    }
}

impl Device for Pretend {
    fn now_micros(&mut self) -> u64 {
        self.micros
    }

    fn unix_millis(&mut self) -> u64 {
        self.unix_ms
    }

    fn buttons(&mut self) -> Buttons {
        let held = self.buttons.held;
        core::mem::replace(&mut self.buttons, Buttons { held, pressed: 0 })
    }

    fn present(&mut self, state: &PpuState) {
        self.ppu = state.clone();
        self.frames_presented = self.frames_presented.saturating_add(1);
    }

    fn sram(&mut self) -> &mut dyn Sram {
        &mut self.sram
    }

    fn log(&mut self, line: &str) {
        self.log.push(line.into());
    }
}
