//! Saves on a cartridge: the game's slots in one 8 KiB bank of battery-backed RAM.
//!
//! The bank has two halves. A change is written to the older one, with a checksum, so the newer one is still whole if
//! the power goes off while the kernel copies. Each half has a header (magic, generation, length of the slots and
//! checksum, `u32` each) and then the slots that are in use: index (`u8`), length (`u16`) and the save.

use crate::codec;
use crate::runner::CartridgeRunner;
use alloc::vec::Vec;
use game::save::{DELETE, LOAD, SAVE, SaveGame};
use game::{Event, Game};

/// The size of the bank.
pub const SAVE_BYTES: usize = 2 * HALF;
const HALF: usize = 4096;
const HEAD: usize = 16;
const MAGIC: u32 = u32::from_le_bytes(*b"LNSV");
/// The most that all slots of a game can take together, with 3 bytes for each slot.
pub const MAX_SAVED_BYTES: usize = HALF - HEAD;

/// Why a cartridge could not act on a save event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveFault {
    /// The game has no slot with this index.
    NoSuchSlot,
    /// There is no save in the slot, or it is from another game or state version.
    NotFound,
    /// The state cannot be written so that it reads back.
    Unsaveable,
    /// The saves would take more than [`MAX_SAVED_BYTES`].
    Full,
}

/// A copy of the bank in the game's memory. The kernel fills it when the console starts, and writes a half back when
/// it changed.
pub struct SaveBank {
    bytes: [u8; SAVE_BYTES],
    /// The half with the newest saves, `None` when neither is whole.
    newest: Option<usize>,
    checked: bool,
    changed: bool,
}

impl Default for SaveBank {
    fn default() -> Self {
        Self::new()
    }
}

impl SaveBank {
    pub const fn new() -> SaveBank {
        SaveBank {
            bytes: [0; SAVE_BYTES],
            newest: None,
            checked: false,
            changed: false,
        }
    }

    /// The bytes of the bank, for the kernel.
    pub const fn bytes(&self) -> &[u8; SAVE_BYTES] {
        &self.bytes
    }

    /// The same, to fill before anything is read.
    pub const fn bytes_mut(&mut self) -> &mut [u8; SAVE_BYTES] {
        &mut self.bytes
    }

    /// Which half has to be written back (1 or 2), once after each change, or 0.
    pub fn take_changed(&mut self) -> u32 {
        match (core::mem::take(&mut self.changed), self.newest) {
            (true, Some(half)) => half as u32 + 1,
            _ => 0,
        }
    }

    /// The save in `slot`.
    pub fn read(&mut self, slot: u8) -> Option<&[u8]> {
        self.slots().find(|&(s, _)| s == slot).map(|(_, save)| save)
    }

    /// Puts `save` in `slot`, or empties it.
    pub fn write(&mut self, slot: u8, save: Option<&[u8]>) -> Result<(), SaveFault> {
        let mut slots = Vec::new();
        let others = self.slots().filter(|&(s, _)| s != slot);
        for (s, save) in others.chain(save.map(|save| (slot, save))) {
            let len = u16::try_from(save.len()).map_err(|_| SaveFault::Full)?;
            slots.push(s);
            slots.extend_from_slice(&len.to_le_bytes());
            slots.extend_from_slice(save);
        }
        if slots.len() > MAX_SAVED_BYTES {
            return Err(SaveFault::Full);
        }
        let generation = self.newest.map_or(0, |half| self.head(half, 4));
        // A half that the kernel did not copy yet is not on the cartridge, so it is not the one to keep.
        let half = match self.newest {
            Some(half) if self.changed => half,
            Some(half) => 1 - half,
            None => 0,
        };
        let out = &mut self.bytes[half * HALF..][..HALF];
        for (at, value) in [
            (0, MAGIC),
            (4, generation.wrapping_add(1)),
            (8, slots.len() as u32),
        ] {
            out[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        out[HEAD..HEAD + slots.len()].copy_from_slice(&slots);
        let sum = checksum(out, slots.len());
        out[12..16].copy_from_slice(&sum.to_le_bytes());
        self.newest = Some(half);
        self.changed = true;
        Ok(())
    }

    fn slots(&mut self) -> impl Iterator<Item = (u8, &[u8])> {
        if !core::mem::replace(&mut self.checked, true) {
            self.newest = match (self.is_whole(0), self.is_whole(1)) {
                (true, true) => {
                    let ahead = self.head(1, 4).wrapping_sub(self.head(0, 4));
                    Some(usize::from((ahead as i32) > 0))
                }
                (first, second) => first.then_some(0).or(second.then_some(1)),
            };
        }
        let mut rest = match self.newest {
            Some(half) => &self.bytes[half * HALF + HEAD..][..self.head(half, 8) as usize],
            None => &[],
        };
        core::iter::from_fn(move || {
            let (head, after) = rest.split_at_checked(3)?;
            let len = usize::from(u16::from_le_bytes([head[1], head[2]]));
            let (save, after) = after.split_at_checked(len)?;
            rest = after;
            Some((head[0], save))
        })
    }

    fn head(&self, half: usize, at: usize) -> u32 {
        word(&self.bytes[half * HALF + at..])
    }

    fn is_whole(&self, half: usize) -> bool {
        let len = self.head(half, 8) as usize;
        self.head(half, 0) == MAGIC
            && len <= MAX_SAVED_BYTES
            && self.head(half, 12) == checksum(&self.bytes[half * HALF..], len)
    }
}

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// Two running sums over the generation, the length and the slots of a half. It needs no multiplication, which is
/// slow on the console.
fn checksum(half: &[u8], len: usize) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in half[4..12].iter().chain(&half[HEAD..HEAD + len]) {
        a = a.wrapping_add(u32::from(byte));
        b = b.wrapping_add(a);
    }
    (b << 16) | (a & 0xFFFF)
}

/// What a save starts with: the game and the version of its state (a cartridge cannot upgrade an older one), then the
/// seed and the tick. The state follows.
const SAVE_HEAD: usize = 16;

fn game_id<G: Game>() -> u32 {
    G::NAME.bytes().fold(0x811C_9DC5, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

/// Acts on a save event. Returns whether the runner has another state now.
pub(crate) fn handle<G: SaveGame>(
    runner: &mut CartridgeRunner<G>,
    event: Event,
    bank: &mut SaveBank,
) -> Result<bool, SaveFault> {
    if G::SLOTS.get(event.id as usize).is_none() {
        return Err(SaveFault::NoSuchSlot);
    }
    let slot = u8::try_from(event.id).map_err(|_| SaveFault::NoSuchSlot)?;
    G::prepare();
    match event.kind {
        SAVE => {
            let mut save = Vec::new();
            for value in [game_id::<G>(), G::STATE_VERSION, runner.seed, runner.tick] {
                save.extend_from_slice(&value.to_le_bytes());
            }
            codec::write(&runner.state, &mut save).map_err(|_| SaveFault::Unsaveable)?;
            let mut again = save[..SAVE_HEAD].to_vec();
            codec::read::<G::State>(&save[SAVE_HEAD..])
                .and_then(|state| codec::write(&state, &mut again))
                .map_err(|_| SaveFault::Unsaveable)?;
            if again != save {
                return Err(SaveFault::Unsaveable);
            }
            bank.write(slot, Some(&save))?;
            Ok(false)
        }
        LOAD => {
            let save = bank.read(slot).ok_or(SaveFault::NotFound)?;
            let (head, state) = save
                .split_at_checked(SAVE_HEAD)
                .filter(|(head, _)| {
                    word(head) == game_id::<G>() && word(&head[4..]) == G::STATE_VERSION
                })
                .ok_or(SaveFault::NotFound)?;
            runner.state = codec::read(state).map_err(|_| SaveFault::NotFound)?;
            runner.seed = word(&head[8..]);
            runner.tick = word(&head[12..]);
            Ok(true)
        }
        DELETE if bank.read(slot).is_some() => bank.write(slot, None).map(|()| false),
        _ => Ok(false),
    }
}
