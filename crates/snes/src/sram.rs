//! Battery-backed Super NES cartridge SRAM (`$70:0000..$70:1FFF`) and [`SaveStore`] adapter.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;
use game::save::SaveStore;

const MAGIC: [u8; 4] = *b"LSRS";
const FORMAT_VER: u8 = 1;
const HEADER_LEN: usize = 8;

/// How much of the 8 KiB of cartridge RAM is used. The game keeps a copy in its own memory, and to read a save of more
/// than this takes more memory than it has.
pub const DEFAULT_SRAM_BYTES: usize = 4096;

/// Fixed-size battery-backed SRAM image storing checksummed named save slots.
#[derive(Clone, Debug)]
pub struct Sram {
    bytes: Vec<u8>,
    dirty: bool,
}

impl Default for Sram {
    fn default() -> Self {
        Self::new(DEFAULT_SRAM_BYTES)
    }
}

impl Sram {
    /// Creates an empty formatted SRAM image of `capacity` bytes (minimum 64 bytes).
    pub fn new(capacity: usize) -> Sram {
        let cap = capacity.max(64);
        let mut bytes = vec![0u8; cap];
        bytes[0..4].copy_from_slice(&MAGIC);
        bytes[4] = FORMAT_VER;
        Sram {
            bytes,
            dirty: false,
        }
    }

    /// Loads an existing cartridge `.srm` byte image, validating magic and slot framing.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Sram, String> {
        if bytes.len() < HEADER_LEN {
            return Err("SRAM image is smaller than 8-byte header".into());
        }
        let sram = Sram {
            bytes,
            dirty: false,
        };
        if sram.is_formatted() {
            // Validate every entry in the image.
            let _ = sram.entries()?;
        }
        Ok(sram)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn as_mut_bytes(&mut self) -> &mut [u8] {
        self.dirty = true;
        &mut self.bytes
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn clear_dirty(&mut self) {
        self.dirty = false;
    }

    /// Number of bytes currently occupied by the header and active save slots.
    pub fn used_bytes(&self) -> usize {
        if !self.is_formatted() {
            return 0;
        }
        match self.entries() {
            Ok(list) if list.is_empty() => 0,
            Ok(list) => list.last().map_or(0, |e| e.end_offset),
            Err(_) => 0,
        }
    }

    fn is_formatted(&self) -> bool {
        self.bytes.len() >= HEADER_LEN && self.bytes[0..4] == MAGIC && self.bytes[4] == FORMAT_VER
    }

    fn entries(&self) -> Result<Vec<SlotEntry>, String> {
        if !self.is_formatted() {
            return Ok(Vec::new());
        }
        let count = usize::from(self.bytes[5]);
        let mut cursor = HEADER_LEN;
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            let Some(&name_len) = self.bytes.get(cursor) else {
                return Err("corrupt SRAM directory: truncated slot name length".into());
            };
            cursor += 1;
            let nlen = usize::from(name_len);
            if nlen == 0 || cursor + nlen + 6 > self.bytes.len() {
                return Err("corrupt SRAM directory: invalid slot header".into());
            }
            let name_bytes = &self.bytes[cursor..cursor + nlen];
            let name = core::str::from_utf8(name_bytes)
                .map_err(|_| String::from("corrupt SRAM directory: non-UTF-8 slot name"))?
                .to_string();
            cursor += nlen;

            let dlen = usize::from(u16::from_le_bytes([
                self.bytes[cursor],
                self.bytes[cursor + 1],
            ]));
            let expected_hash = u32::from_le_bytes([
                self.bytes[cursor + 2],
                self.bytes[cursor + 3],
                self.bytes[cursor + 4],
                self.bytes[cursor + 5],
            ]);
            cursor += 6;
            if cursor + dlen > self.bytes.len() {
                return Err("corrupt SRAM directory: slot payload exceeds SRAM size".into());
            }
            let payload = &self.bytes[cursor..cursor + dlen];
            if fnv1a_32(payload) != expected_hash {
                return Err(format!("corrupt SRAM slot {name:?}: checksum mismatch"));
            }
            let data = core::str::from_utf8(payload)
                .map_err(|_| format!("corrupt SRAM slot {name:?}: payload is not UTF-8"))?
                .to_string();
            cursor += dlen;
            out.push(SlotEntry {
                name,
                data,
                end_offset: cursor,
            });
        }
        Ok(out)
    }

    fn repack(&mut self, entries: &[SlotEntry]) -> Result<(), String> {
        if entries.len() > 255 {
            return Err("SRAM supports at most 255 slots".into());
        }
        let mut needed = HEADER_LEN;
        for e in entries {
            if e.name.is_empty() || e.name.len() > 255 {
                return Err("invalid SRAM slot name length".into());
            }
            if e.data.len() > usize::from(u16::MAX) {
                return Err("save payload exceeds 64 KB SRAM limit".into());
            }
            needed = needed.saturating_add(1 + e.name.len() + 6 + e.data.len());
        }
        if needed > self.bytes.len() {
            return Err(format!(
                "save requires {needed} bytes, exceeding {} bytes of cartridge SRAM",
                self.bytes.len()
            ));
        }

        self.bytes.fill(0);
        self.bytes[0..4].copy_from_slice(&MAGIC);
        self.bytes[4] = FORMAT_VER;
        self.bytes[5] = entries.len() as u8;
        let mut cursor = HEADER_LEN;
        for e in entries {
            let nb = e.name.as_bytes();
            let db = e.data.as_bytes();
            self.bytes[cursor] = nb.len() as u8;
            cursor += 1;
            self.bytes[cursor..cursor + nb.len()].copy_from_slice(nb);
            cursor += nb.len();
            self.bytes[cursor..cursor + 2].copy_from_slice(&(db.len() as u16).to_le_bytes());
            self.bytes[cursor + 2..cursor + 6].copy_from_slice(&fnv1a_32(db).to_le_bytes());
            cursor += 6;
            self.bytes[cursor..cursor + db.len()].copy_from_slice(db);
            cursor += db.len();
        }
        self.dirty = true;
        Ok(())
    }

    pub fn read_slot(&self, slot: &str) -> Result<Option<String>, String> {
        let list = self.entries()?;
        Ok(list.into_iter().find(|e| e.name == slot).map(|e| e.data))
    }

    pub fn write_slot(&mut self, slot: &str, text: &str) -> Result<(), String> {
        // A directory that cannot be read, such as one that lost power while it was written, must not stop the game from
        // ever saving again.
        let mut list = self.entries().unwrap_or_default();
        if let Some(existing) = list.iter_mut().find(|e| e.name == slot) {
            existing.data = text.to_string();
        } else {
            list.push(SlotEntry {
                name: slot.to_string(),
                data: text.to_string(),
                end_offset: 0,
            });
        }
        self.repack(&list)
    }

    pub fn remove_slot(&mut self, slot: &str) -> Result<bool, String> {
        if !self.is_formatted() {
            return Ok(false);
        }
        let mut list = self.entries()?;
        let before = list.len();
        list.retain(|e| e.name != slot);
        let removed = list.len() != before;
        if removed {
            self.repack(&list)?;
        }
        Ok(removed)
    }

    pub fn list_slots(&self) -> Result<Vec<String>, String> {
        Ok(self.entries()?.into_iter().map(|e| e.name).collect())
    }
}

struct SlotEntry {
    name: String,
    data: String,
    end_offset: usize,
}

fn fnv1a_32(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for &b in bytes {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// Adapts [`Sram`] to [`game::save::SaveStore`].
pub struct SramStore<'a> {
    sram: RefCell<&'a mut Sram>,
}

impl<'a> SramStore<'a> {
    pub fn new(sram: &'a mut Sram) -> SramStore<'a> {
        SramStore {
            sram: RefCell::new(sram),
        }
    }
}

impl SaveStore for SramStore<'_> {
    fn read(&self, slot: &str) -> Result<Option<String>, String> {
        self.sram.borrow().read_slot(slot)
    }

    fn write(&mut self, slot: &str, text: &str) -> Result<(), String> {
        self.sram.get_mut().write_slot(slot, text)
    }

    fn remove(&mut self, slot: &str) -> Result<bool, String> {
        self.sram.get_mut().remove_slot(slot)
    }

    fn slots(&self) -> Result<Vec<String>, String> {
        self.sram.borrow().list_slots()
    }
}
