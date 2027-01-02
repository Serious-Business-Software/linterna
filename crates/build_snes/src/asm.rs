//! Machine code of the 65C816: a list of instructions with labels, a small assembler for code written by hand, and the
//! layout that picks short or long branches and puts code into banks.

use std::collections::HashMap;

/// A place in [`Code`] to jump to.
pub type Label = u32;

/// Something outside a piece of code whose address is known only when everything has its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Addr(u32),
    /// A Wasm function.
    Func(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ins {
    Bytes(Vec<u8>),
    /// A conditional branch, by its opcode.
    Branch(u8, Label),
    Jump(Label),
    Here(Label),
    /// An instruction with a 16-bit address in the same bank: opcode and label.
    Abs(u8, Label),
    Call(Target),
    /// `JMP` through a table of labels, by the offset in X.
    Switch(Vec<Label>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Code {
    pub ins: Vec<Ins>,
    labels: u32,
}

pub const BCC: u8 = 0x90;
pub const BCS: u8 = 0xB0;
pub const BEQ: u8 = 0xF0;
pub const BNE: u8 = 0xD0;
pub const BMI: u8 = 0x30;
pub const BPL: u8 = 0x10;
pub const BVC: u8 = 0x50;

impl Code {
    pub fn label(&mut self) -> Label {
        self.labels += 1;
        self.labels - 1
    }

    pub fn here(&mut self, label: Label) {
        self.ins.push(Ins::Here(label));
    }

    pub fn bytes(&mut self, bytes: &[u8]) {
        self.ins.push(Ins::Bytes(bytes.to_vec()));
    }

    /// `op` without an operand, or on a register.
    pub fn op(&mut self, op: &str) {
        let byte = implied(op).unwrap_or_else(|| panic!("no such instruction: {op}"));
        self.bytes(&[byte]);
    }

    /// `op` with a 16-bit number.
    pub fn imm(&mut self, op: &str, value: u16) {
        let opcode = immediate(op).unwrap_or_else(|| panic!("no such instruction: {op} #"));
        let [lo, hi] = value.to_le_bytes();
        self.bytes(&[opcode, lo, hi]);
    }

    /// `op` with the memory at `address`, which is in the direct page or the data bank when it is small enough, plus
    /// the register `index` (`x`, `y` or nothing).
    pub fn mem(&mut self, op: &str, address: u32, index: &str) {
        let wide = index == "y";
        let width = match address {
            0..=0xFF if !wide => 1,
            0..=0xFFFF => 2,
            _ => 3,
        };
        let size = ["d", "a", "l"][width - 1];
        let opcode = address_opcode(op, size, index)
            .unwrap_or_else(|| panic!("no such instruction: {op} ${address:X},{index}"));
        self.bytes(&[&[opcode], &address.to_le_bytes()[..width]].concat());
    }

    /// Assembles `source`, one instruction a line. `name:` is a label, `;` starts a comment, and a number has the width
    /// that its digits show: `$12` is in the direct page, `$1234` in the data bank and `$123456` anywhere. `sep #$20`
    /// makes the numbers for the accumulator bytes, until `rep`. Panics on a mistake, since the source is part of this
    /// program.
    pub fn asm(&mut self, source: &str) {
        let mut names = HashMap::new();
        let mut short = false;
        for line in source.lines() {
            let line = line.split(';').next().unwrap_or("").trim();
            if let Some(name) = line.strip_suffix(':') {
                let label = self.named(&mut names, name);
                self.here(label);
            } else if let Some(data) = line.strip_prefix(".byte ") {
                let bytes: Vec<u8> = data.split(',').map(|b| number(b.trim()) as u8).collect();
                self.bytes(&bytes);
            } else if !line.is_empty() {
                let (op, operand) = line.split_once(' ').unwrap_or((line, ""));
                let operand = operand.trim();
                match op {
                    "sep" => short = true,
                    "rep" => short = false,
                    _ => {}
                }
                let ins = self.instruction(&mut names, op, operand, short);
                self.ins
                    .push(ins.unwrap_or_else(|| panic!("no such instruction: {line}")));
            }
        }
    }

    fn named(&mut self, names: &mut HashMap<String, Label>, name: &str) -> Label {
        if let Some(label) = names.get(name) {
            return *label;
        }
        let label = self.label();
        names.insert(name.to_string(), label);
        label
    }

    fn instruction(
        &mut self,
        names: &mut HashMap<String, Label>,
        op: &str,
        operand: &str,
        short: bool,
    ) -> Option<Ins> {
        if operand.is_empty() || operand == "a" {
            return implied(op).map(|byte| Ins::Bytes(vec![byte]));
        }
        let branch = match op {
            "bcc" => Some(BCC),
            "bcs" => Some(BCS),
            "beq" => Some(BEQ),
            "bne" => Some(BNE),
            "bmi" => Some(BMI),
            "bpl" => Some(BPL),
            "bvc" => Some(BVC),
            _ => None,
        };
        if let Some(opcode) = branch {
            return Some(Ins::Branch(opcode, self.named(names, operand)));
        }
        if let Some(value) = operand.strip_prefix('#') {
            let opcode = immediate(op)?;
            if value.starts_with(|c: char| c.is_ascii_lowercase()) {
                return Some(Ins::Abs(opcode, self.named(names, value)));
            }
            let one = short && group_one(op).is_some() || matches!(op, "sep" | "rep");
            let value = number(value).to_le_bytes();
            return Some(Ins::Bytes(
                [&[opcode], &value[..if one { 1 } else { 2 }]].concat(),
            ));
        }
        if op == "mvn" {
            let (from, to) = operand.split_once(',')?;
            return Some(Ins::Bytes(vec![
                0x54,
                number(to.trim()) as u8,
                number(from.trim()) as u8,
            ]));
        }
        if !operand.contains('$') {
            let (name, index) = operand.split_once(',').unwrap_or((operand, ""));
            let label = self.named(names, name);
            return match (op, index) {
                ("jmp" | "bra", "") => Some(Ins::Jump(label)),
                ("jsr", "") => Some(Ins::Abs(0x20, label)),
                _ => Some(Ins::Abs(address_opcode(op, "a", index)?, label)),
            };
        }
        let (kind, rest) = match operand.as_bytes()[0] {
            b'(' => ("(", &operand[1..]),
            b'[' => ("[", &operand[1..]),
            _ => ("", operand),
        };
        let digits: String = rest[1..]
            .chars()
            .take_while(char::is_ascii_hexdigit)
            .collect();
        let width = digits.len().div_ceil(2);
        let index = rest[1 + digits.len()..].trim_start_matches([')', ']', ',']);
        let size = ["d", "a", "l"][width - 1];
        let opcode = address_opcode(op, &format!("{kind}{size}"), index)?;
        let value = number(&rest[..1 + digits.len()]).to_le_bytes();
        Some(Ins::Bytes([&[opcode], &value[..width]].concat()))
    }
}

/// A number, `$` for hexadecimal and `-` for its negative.
fn number(text: &str) -> u32 {
    let (text, negative) = text.strip_prefix('-').map_or((text, false), |t| (t, true));
    let value = match text.strip_prefix('$') {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => text.parse(),
    };
    let value = value.unwrap_or_else(|_| panic!("not a number: {text}"));
    if negative {
        value.wrapping_neg()
    } else {
        value
    }
}

fn implied(op: &str) -> Option<u8> {
    Some(match op {
        "asl" => 0x0A,
        "lsr" => 0x4A,
        "rol" => 0x2A,
        "ror" => 0x6A,
        "inc" => 0x1A,
        "dec" => 0x3A,
        "clc" => 0x18,
        "sec" => 0x38,
        "sei" => 0x78,
        "xce" => 0xFB,
        "xba" => 0xEB,
        "tax" => 0xAA,
        "tay" => 0xA8,
        "txa" => 0x8A,
        "tya" => 0x98,
        "txy" => 0x9B,
        "tyx" => 0xBB,
        "tcd" => 0x5B,
        "tcs" => 0x1B,
        "tsc" => 0x3B,
        "inx" => 0xE8,
        "iny" => 0xC8,
        "dex" => 0xCA,
        "dey" => 0x88,
        "pha" => 0x48,
        "pla" => 0x68,
        "phx" => 0xDA,
        "plx" => 0xFA,
        "phy" => 0x5A,
        "ply" => 0x7A,
        "phb" => 0x8B,
        "phk" => 0x4B,
        "plb" => 0xAB,
        "phd" => 0x0B,
        "pld" => 0x2B,
        "nop" => 0xEA,
        "rts" => 0x60,
        "rtl" => 0x6B,
        "rti" => 0x40,
        "wai" => 0xCB,
        "stp" => 0xDB,
        _ => return None,
    })
}

/// The opcode of the eight instructions that have every way to address memory, without the bits for the way.
fn group_one(op: &str) -> Option<u8> {
    let at = ["ora", "and", "eor", "adc", "sta", "lda", "cmp", "sbc"];
    at.iter().position(|o| *o == op).map(|i| (i as u8) << 5)
}

fn immediate(op: &str) -> Option<u8> {
    Some(match op {
        "ldx" => 0xA2,
        "ldy" => 0xA0,
        "cpx" => 0xE0,
        "cpy" => 0xC0,
        "bit" => 0x89,
        "rep" => 0xC2,
        "sep" => 0xE2,
        "pea" => 0xF4,
        "sta" => return None,
        _ => group_one(op)? | 0x09,
    })
}

/// The opcode of `op` with an address of `size` (`d` direct page, `a` absolute, `l` long, with `(` or `[` when it is
/// the address of an address) and an `index` register.
fn address_opcode(op: &str, size: &str, index: &str) -> Option<u8> {
    if let Some(base) = group_one(op) {
        let way = match (size, index) {
            ("d", "") => 0x05,
            ("d", "x") => 0x15,
            ("d", "s") => 0x03,
            ("a", "") => 0x0D,
            ("a", "x") => 0x1D,
            ("a", "y") => 0x19,
            ("l", "") => 0x0F,
            ("l", "x") => 0x1F,
            ("(d", "") => 0x12,
            ("(d", "y") => 0x11,
            ("[d", "") => 0x07,
            ("[d", "y") => 0x17,
            _ => return None,
        };
        return Some(base | way);
    }
    // Direct page, direct page with an index, absolute, absolute with an index.
    let shifts = |base: u8| {
        [
            Some(base | 0x06),
            Some(base | 0x16),
            Some(base | 0x0E),
            Some(base | 0x1E),
        ]
    };
    let ways = match op {
        "asl" => shifts(0x00),
        "rol" => shifts(0x20),
        "lsr" => shifts(0x40),
        "ror" => shifts(0x60),
        "dec" => shifts(0xC0),
        "inc" => shifts(0xE0),
        "ldx" => [Some(0xA6), None, Some(0xAE), None],
        "ldy" => [Some(0xA4), Some(0xB4), Some(0xAC), Some(0xBC)],
        "stx" => [Some(0x86), None, Some(0x8E), None],
        "sty" => [Some(0x84), Some(0x94), Some(0x8C), None],
        "stz" => [Some(0x64), Some(0x74), Some(0x9C), Some(0x9E)],
        "bit" => [Some(0x24), None, Some(0x2C), None],
        "cpx" => [Some(0xE4), None, Some(0xEC), None],
        "cpy" => [Some(0xC4), None, Some(0xCC), None],
        "pei" => [Some(0xD4), None, None, None],
        "jsl" if size == "l" => return Some(0x22),
        "jml" if size == "l" => return Some(0x5C),
        "jml" if size == "[a" => return Some(0xDC),
        _ => return None,
    };
    match (size, index) {
        ("d", "") => ways[0],
        ("d", "x") => ways[1],
        ("a", "") => ways[2],
        ("a", "x") => ways[3],
        ("a", "y") if op == "ldx" => Some(0xBE),
        _ => None,
    }
}
