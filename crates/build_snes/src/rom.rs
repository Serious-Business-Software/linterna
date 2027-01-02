//! The banks of a cartridge, and where code goes in them.

use crate::asm::{Code, Ins, Target};
use anyhow::{Result, ensure};

/// The bytes of a bank that code and data may use. The header is above them in the first bank.
const BANK_BYTES: usize = 0x7FB0;
/// Room for the jump to the next bank in code that is longer than a bank.
const BRIDGE: usize = 4;
/// What the first bank keeps for the kernel. Of the banks that run fast, only the first 64 reach the registers too.
const KEPT: usize = 0x1000;
/// A 4 MiB cartridge.
const MAX_BANKS: usize = 128;

/// The 32 KiB banks of a LoROM cartridge, which the CPU sees at `$8000` of the banks from `$80` on.
#[derive(Default)]
pub(crate) struct Rom {
    pub banks: Vec<Vec<u8>>,
    /// Addresses to fill in when everything has its place.
    fixups: Vec<(usize, usize, Target)>,
}

/// How many bytes of `bank` are for anyone.
fn room(bank: usize) -> usize {
    if bank == 0 {
        BANK_BYTES - KEPT
    } else {
        BANK_BYTES
    }
}

fn address(bank: usize, offset: usize) -> u32 {
    ((0x80 + bank as u32) << 16) + 0x8000 + offset as u32
}

impl Rom {
    fn bank(&mut self, bank: usize) -> &mut Vec<u8> {
        while self.banks.len() <= bank {
            self.banks.push(Vec::new());
        }
        &mut self.banks[bank]
    }

    /// The bank for `len` more bytes: the last one, or a new one when they fit only there.
    fn bank_for(&mut self, len: usize) -> Result<usize> {
        let last = self.banks.len().max(1) - 1;
        let fits = self.bank(last).len() + len <= room(last);
        let bank = if fits { last } else { last + 1 };
        ensure!(
            bank < MAX_BANKS,
            "the game needs more than the 4 MiB of ROM that a cartridge can have"
        );
        self.bank(bank);
        Ok(bank)
    }

    /// Puts `bytes` into one bank, which has to have room for them.
    pub fn place_data(&mut self, bytes: &[u8]) -> Result<u32> {
        let bank = self.bank_for(bytes.len())?;
        let at = address(bank, self.banks[bank].len());
        self.banks[bank].extend_from_slice(bytes);
        Ok(at)
    }

    /// Puts `code` into a bank, or into several with jumps between them when it is longer than one. Returns the address
    /// of its first instruction and of each of its labels.
    pub fn place(&mut self, code: &Code) -> Result<(u32, Vec<u32>)> {
        let mut bank = self.banks.len().max(1) - 1;
        let mut layout = Layout::new(code, room(bank));
        let mut start = self.bank(bank).len();
        layout.settle(start);
        if layout.banks > 1 {
            // It does not fit here, but maybe into a bank of its own.
            (bank, start) = (bank + 1, 0);
            layout = Layout::new(code, room(bank));
            layout.settle(0);
        }
        ensure!(
            bank + layout.banks <= MAX_BANKS,
            "the game needs more than the 4 MiB of ROM that a cartridge can have"
        );
        Ok(self.put(code, &layout, bank, start))
    }

    /// Puts `code` into the part of the first bank that is kept for the kernel.
    pub fn place_kernel(&mut self, code: &Code) -> Result<(u32, Vec<u32>)> {
        let mut layout = Layout::new(code, BANK_BYTES);
        let start = self.bank(0).len();
        layout.settle(start);
        ensure!(
            layout.banks == 1,
            "the kernel of the cartridge is too large"
        );
        Ok(self.put(code, &layout, 0, start))
    }

    fn put(&mut self, code: &Code, layout: &Layout, bank: usize, start: usize) -> (u32, Vec<u32>) {
        let labels = layout.labels.iter().map(|(b, o)| address(bank + b, *o));
        let labels: Vec<u32> = labels.collect();
        for (i, ins) in code.ins.iter().enumerate() {
            let (b, offset) = layout.places[i];
            let here = bank + b;
            let at = address(here, offset);
            if b > 0 && offset == 0 && layout.places[i - 1].0 < b {
                let [lo, hi, k, _] = at.to_le_bytes();
                self.bank(here - 1).extend([0x5C, lo, hi, k]);
            }
            let bytes = layout.encode(ins, i, at, &labels);
            if let Ins::Call(target) = ins {
                self.fixups.push((here, offset + 1, *target));
            }
            debug_assert_eq!(self.bank(here).len(), offset);
            self.bank(here).extend(bytes);
        }
        (address(bank, start), labels)
    }

    /// Changes bytes that are there already.
    pub fn patch(&mut self, at: u32, bytes: &[u8]) {
        let (bank, offset) = ((at >> 16) as usize - 0x80, (at & 0x7FFF) as usize);
        self.banks[bank][offset..offset + bytes.len()].copy_from_slice(bytes);
    }

    /// Fills in the addresses that `find` gives for the targets of calls.
    pub fn link(&mut self, find: impl Fn(Target) -> u32) {
        for (bank, offset, target) in std::mem::take(&mut self.fixups) {
            let bytes = find(target).to_le_bytes();
            self.banks[bank][offset..offset + 3].copy_from_slice(&bytes[..3]);
        }
    }
}

/// Where each instruction goes, in banks counted from the first and offsets into them.
struct Layout<'a> {
    code: &'a Code,
    /// How long the form of each jump is: 0 reaches 127 bytes, 1 the bank and 2 everything.
    reach: Vec<u8>,
    places: Vec<(usize, usize)>,
    labels: Vec<(usize, usize)>,
    banks: usize,
    /// Where the first bank ends.
    first_room: usize,
}

impl Layout<'_> {
    fn new(code: &Code, first_room: usize) -> Layout<'_> {
        Layout {
            code,
            reach: vec![0; code.ins.len()],
            places: vec![(0, 0); code.ins.len()],
            labels: Vec::new(),
            banks: 1,
            first_room,
        }
    }

    fn size(&self, i: usize) -> usize {
        let reach = usize::from(self.reach[i]);
        match &self.code.ins[i] {
            Ins::Bytes(bytes) => bytes.len(),
            Ins::Branch(..) => [2, 5, 6][reach],
            Ins::Jump(_) => [2, 3, 4][reach],
            Ins::Here(_) => 0,
            Ins::Abs(..) => 3,
            Ins::Call(_) => 4,
            // The jump, the table and, when the code is in several banks, a jump for each label.
            Ins::Switch(labels) => 3 + labels.len() * if reach == 2 { 6 } else { 2 },
        }
    }

    /// Finds the shortest form of every jump that reaches its label, for code that starts at `start` in its bank.
    fn settle(&mut self, start: usize) {
        loop {
            self.assign(start);
            let mut grown = false;
            for (i, ins) in self.code.ins.iter().enumerate() {
                let (bank, offset) = self.places[i];
                let needs = match ins {
                    Ins::Branch(_, label) | Ins::Jump(label) => {
                        let (to_bank, to) = self.labels[*label as usize];
                        let distance = to as i64 - (offset as i64 + 2);
                        match distance {
                            _ if bank != to_bank => 2,
                            -128..=127 => 0,
                            _ => 1,
                        }
                    }
                    Ins::Switch(_) if self.banks > 1 => 2,
                    _ => 0,
                };
                if needs > self.reach[i] {
                    self.reach[i] = needs;
                    grown = true;
                }
            }
            if !grown {
                return;
            }
        }
    }

    fn assign(&mut self, start: usize) {
        let (mut bank, mut offset) = (0, start);
        self.labels.clear();
        for i in 0..self.code.ins.len() {
            let size = self.size(i);
            let room = if bank == 0 {
                self.first_room
            } else {
                BANK_BYTES
            };
            if offset + size + BRIDGE > room {
                (bank, offset) = (bank + 1, 0);
            }
            self.places[i] = (bank, offset);
            if let Ins::Here(label) = self.code.ins[i] {
                let label = label as usize;
                self.labels.resize(self.labels.len().max(label + 1), (0, 0));
                self.labels[label] = (bank, offset);
            }
            offset += size;
        }
        self.banks = bank + 1;
    }

    fn encode(&self, ins: &Ins, i: usize, at: u32, labels: &[u32]) -> Vec<u8> {
        let to = |label: &u32| labels[*label as usize].to_le_bytes();
        let short = |label: &u32| (labels[*label as usize] as i64 - i64::from(at) - 2) as u8;
        match (ins, self.reach[i]) {
            (Ins::Bytes(bytes), _) => bytes.clone(),
            (Ins::Here(_), _) => Vec::new(),
            (Ins::Call(_), _) => vec![0x22, 0, 0, 0],
            (Ins::Branch(op, label), 0) => vec![*op, short(label)],
            (Ins::Jump(label), 0) => vec![0x80, short(label)],
            // The opposite branch over a jump.
            (Ins::Branch(op, label), 1) => vec![op ^ 0x20, 3, 0x4C, to(label)[0], to(label)[1]],
            (Ins::Branch(op, label), _) => {
                let [lo, hi, bank, _] = to(label);
                vec![op ^ 0x20, 4, 0x5C, lo, hi, bank]
            }
            (Ins::Jump(label), 1) => vec![0x4C, to(label)[0], to(label)[1]],
            (Ins::Jump(label), _) => vec![0x5C, to(label)[0], to(label)[1], to(label)[2]],
            (Ins::Abs(op, label), _) => {
                assert_eq!(labels[*label as usize] >> 16, at >> 16, "code in one bank");
                vec![*op, to(label)[0], to(label)[1]]
            }
            (Ins::Switch(targets), reach) => {
                let table = (at + 3) as u16;
                let mut bytes = vec![0x7C, table as u8, (table >> 8) as u8];
                let stubs = table + 2 * targets.len() as u16;
                for (n, label) in targets.iter().enumerate() {
                    let entry = if reach == 2 {
                        stubs + 4 * n as u16
                    } else {
                        labels[*label as usize] as u16
                    };
                    bytes.extend(entry.to_le_bytes());
                }
                if reach == 2 {
                    for label in targets {
                        bytes.extend([0x5C, to(label)[0], to(label)[1], to(label)[2]]);
                    }
                }
                bytes
            }
        }
    }
}
