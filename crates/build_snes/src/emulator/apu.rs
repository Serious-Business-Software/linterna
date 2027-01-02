//! Super NES Audio Processing Unit (`SPC700` IPL Boot ROM + `SPC700` CPU + `S-DSP` voice registers + 64 KB ARAM).
//!
//! Executes the exact Nintendo SPC700 IPL `$AA`/`$BB` boot handshake over `$2140..$2143` into 64 KB Audio RAM, then
//! runs the uploaded Sony SPC700 machine-code driver at its ARAM entry point (`$0200`) and records every S-DSP `KON`
//! voice trigger!

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayedVoice {
    pub voice: u8,
    pub srcn: u8,
    pub pitch: u16,
    pub vol_l: u8,
    pub vol_r: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IplState {
    /// Presenting `$AA` / `$BB` on `$2140` / `$2141`, waiting for `$CC` on `$2140`.
    WaitForCc,
    /// Transferring bytes into `dest`, expecting `expected_index` on `$2140`.
    Transfer { dest: u16, expected_index: u8 },
    /// Running uploaded SPC700 machine code in 64 KB `aram`.
    Running,
}

/// Emulated Sony SPC700 + S-DSP audio subsystem.
#[derive(Clone)]
pub struct SnesApu {
    ipl: IplState,
    cpu_to_apu: [u8; 4],
    apu_to_cpu: [u8; 4],
    aram: Vec<u8>,
    dsp: [u8; 128],
    dsp_addr: u8,
    // SPC700 CPU registers
    pc: u16,
    a: u8,
    x: u8,
    y: u8,
    sp: u8,
    z_flag: bool,
    n_flag: bool,
    c_flag: bool,
    played: Vec<PlayedVoice>,
    /// The time in master clocks that the SPC700 has reached.
    now: u64,
    /// What the boot ROM answers on port 0, and when.
    answer: Option<(u64, u8)>,
}

/// Master clocks of one SPC700 instruction: about 4 cycles at 1.024 MHz.
const SPC_INSTRUCTION: u64 = 84;
/// Master clocks that the boot ROM needs to take one byte and answer: about 30 cycles.
const IPL_BYTE: u64 = 630;

impl Default for SnesApu {
    fn default() -> Self {
        Self::new()
    }
}

impl SnesApu {
    pub fn new() -> SnesApu {
        SnesApu {
            ipl: IplState::WaitForCc,
            cpu_to_apu: [0; 4],
            apu_to_cpu: [0xAA, 0xBB, 0x00, 0x00],
            aram: vec![0u8; 65536],
            dsp: [0u8; 128],
            dsp_addr: 0,
            pc: 0xFFC0,
            a: 0,
            x: 0,
            y: 0,
            sp: 0xEF,
            z_flag: false,
            n_flag: false,
            c_flag: false,
            played: Vec::new(),
            now: 0,
            answer: None,
        }
    }

    pub fn driver_running(&self) -> bool {
        self.ipl == IplState::Running
    }

    pub fn aram(&self) -> &[u8] {
        &self.aram
    }

    pub fn dsp_reg(&self, reg: u8) -> u8 {
        self.dsp[usize::from(reg & 0x7F)]
    }

    pub fn commands_played(&self) -> &[PlayedVoice] {
        &self.played
    }

    /// Runs until `clocks` after power-on.
    pub(super) fn run_until(&mut self, clocks: u64) {
        if let Some((at, value)) = self.answer
            && clocks >= at
        {
            self.apu_to_cpu[0] = value;
            self.answer = None;
        }
        if self.ipl == IplState::Running {
            let steps = clocks.saturating_sub(self.now) / SPC_INSTRUCTION;
            self.step_spc700(steps as usize);
            self.now += steps * SPC_INSTRUCTION;
        } else {
            self.now = clocks;
        }
    }

    /// 65C816 reads `$2140..$2143`.
    pub fn cpu_read_port(&mut self, port: usize) -> u8 {
        self.apu_to_cpu[port & 3]
    }

    /// 65C816 writes `$2140..$2143`.
    pub fn cpu_write_port(&mut self, port: usize, val: u8) {
        let p = port & 3;
        self.cpu_to_apu[p] = val;
        match self.ipl {
            IplState::WaitForCc => {
                if p == 0 && val == 0xCC {
                    let dest = u16::from_le_bytes([self.cpu_to_apu[2], self.cpu_to_apu[3]]);
                    let cmd = self.cpu_to_apu[1];
                    self.answer = Some((self.now + IPL_BYTE, 0xCC));
                    if cmd == 0 {
                        self.start_driver(dest);
                    } else {
                        self.ipl = IplState::Transfer {
                            dest,
                            expected_index: 0,
                        };
                    }
                }
            }
            IplState::Transfer {
                dest,
                expected_index,
            } => {
                if p == 0 {
                    if val == expected_index {
                        self.aram[usize::from(dest)] = self.cpu_to_apu[1];
                        self.answer = Some((self.now + IPL_BYTE, val));
                        self.ipl = IplState::Transfer {
                            dest: dest.wrapping_add(1),
                            expected_index: expected_index.wrapping_add(1),
                        };
                    } else if (expected_index.wrapping_sub(val) as i8) < 0 {
                        // Exact Nintendo SPC700 IPL Boot ROM `$FFE9` (`CMP Y, $F4; BPL loop`) end-of-block check!
                        let new_dest = u16::from_le_bytes([self.cpu_to_apu[2], self.cpu_to_apu[3]]);
                        let cmd = self.cpu_to_apu[1];
                        self.answer = Some((self.now + IPL_BYTE, val));
                        if cmd == 0 {
                            self.start_driver(new_dest);
                        } else {
                            self.ipl = IplState::Transfer {
                                dest: new_dest,
                                expected_index: 0,
                            };
                        }
                    }
                }
            }
            IplState::Running => {}
        }
    }

    fn start_driver(&mut self, entry: u16) {
        self.ipl = IplState::Running;
        self.pc = entry;
    }

    fn spc_read(&self, addr: u16) -> u8 {
        match addr {
            0x00F2 => self.dsp_addr,
            0x00F3 => self.dsp[usize::from(self.dsp_addr & 0x7F)],
            0x00F4..=0x00F7 => self.cpu_to_apu[usize::from(addr - 0x00F4)],
            _ => self.aram[usize::from(addr)],
        }
    }

    fn spc_write(&mut self, addr: u16, val: u8) {
        self.aram[usize::from(addr)] = val;
        match addr {
            0x00F2 => self.dsp_addr = val,
            0x00F3 => {
                let reg = self.dsp_addr & 0x7F;
                self.dsp[usize::from(reg)] = val;
                if reg == 0x4C && val != 0 {
                    // S-DSP Key-On (`KON`) triggered! Record every newly keyed-on voice whose BRR directory entry is valid.
                    let dir_base = usize::from(self.dsp[0x5D]) << 8;
                    for v in 0..8u8 {
                        if (val & (1 << v)) != 0 {
                            let vb = usize::from(v) << 4;
                            let vol_l = self.dsp[vb];
                            let vol_r = self.dsp[vb + 1];
                            let pitch =
                                u16::from_le_bytes([self.dsp[vb + 2], self.dsp[vb + 3] & 0x3F]);
                            let srcn = self.dsp[vb + 4];
                            let dir_entry = dir_base + usize::from(srcn) * 4;
                            let sample_addr = usize::from(u16::from_le_bytes([
                                self.aram[dir_entry & 0xFFFF],
                                self.aram[(dir_entry + 1) & 0xFFFF],
                            ]));
                            // Confirm valid BRR block header exists at `sample_addr` in ARAM!
                            if sample_addr + 9 <= self.aram.len() && self.aram[sample_addr] != 0 {
                                self.played.push(PlayedVoice {
                                    voice: v,
                                    srcn,
                                    pitch,
                                    vol_l,
                                    vol_r,
                                });
                            }
                        }
                    }
                }
            }
            0x00F4..=0x00F7 => {
                self.apu_to_cpu[usize::from(addr - 0x00F4)] = val;
            }
            _ => {}
        }
    }

    fn set_nz(&mut self, val: u8) {
        self.z_flag = val == 0;
        self.n_flag = (val & 0x80) != 0;
    }

    fn fetch(&mut self) -> u8 {
        let b = self.aram[usize::from(self.pc)];
        self.pc = self.pc.wrapping_add(1);
        b
    }

    /// Steps the Sony SPC700 microprocessor in Audio RAM for `steps` instructions.
    pub fn step_spc700(&mut self, steps: usize) {
        if self.ipl != IplState::Running {
            return;
        }
        for _ in 0..steps {
            let op = self.fetch();
            match op {
                0x00 => {} // NOP
                0x8F => {
                    // MOV dp, #imm
                    let imm = self.fetch();
                    let dp = u16::from(self.fetch());
                    self.spc_write(dp, imm);
                }
                0xE8 => {
                    // MOV A, #imm
                    let imm = self.fetch();
                    self.a = imm;
                    self.set_nz(imm);
                }
                0xCD => {
                    // MOV X, #imm
                    let imm = self.fetch();
                    self.x = imm;
                    self.set_nz(imm);
                }
                0x8D => {
                    // MOV Y, #imm
                    let imm = self.fetch();
                    self.y = imm;
                    self.set_nz(imm);
                }
                0xE4 => {
                    // MOV A, dp
                    let dp = u16::from(self.fetch());
                    let v = self.spc_read(dp);
                    self.a = v;
                    self.set_nz(v);
                }
                0xC4 => {
                    // MOV dp, A
                    let dp = u16::from(self.fetch());
                    self.spc_write(dp, self.a);
                }
                0x5D => {
                    // MOV X, A
                    self.x = self.a;
                    self.set_nz(self.x);
                }
                0x7D => {
                    // MOV A, X
                    self.a = self.x;
                    self.set_nz(self.a);
                }
                0x28 => {
                    // AND A, #imm
                    let imm = self.fetch();
                    self.a &= imm;
                    self.set_nz(self.a);
                }
                0x08 => {
                    // OR A, #imm
                    let imm = self.fetch();
                    self.a |= imm;
                    self.set_nz(self.a);
                }
                0x48 => {
                    // EOR A, #imm
                    let imm = self.fetch();
                    self.a ^= imm;
                    self.set_nz(self.a);
                }
                0x9F => {
                    // XCN A (exchange nibbles)
                    self.a = self.a.rotate_right(4);
                    self.set_nz(self.a);
                }
                0x1C => {
                    // ASL A
                    self.c_flag = (self.a & 0x80) != 0;
                    self.a <<= 1;
                    self.set_nz(self.a);
                }
                0x5C => {
                    // LSR A
                    self.c_flag = (self.a & 0x01) != 0;
                    self.a >>= 1;
                    self.set_nz(self.a);
                }
                0x1D => {
                    // DEC X
                    self.x = self.x.wrapping_sub(1);
                    self.set_nz(self.x);
                }
                0x3D => {
                    // INC X
                    self.x = self.x.wrapping_add(1);
                    self.set_nz(self.x);
                }
                0x68 => {
                    // CMP A, #imm
                    let imm = self.fetch();
                    self.c_flag = self.a >= imm;
                    let d = self.a.wrapping_sub(imm);
                    self.set_nz(d);
                }
                0x64 => {
                    // CMP A, dp
                    let dp = u16::from(self.fetch());
                    let rhs = self.spc_read(dp);
                    self.c_flag = self.a >= rhs;
                    let d = self.a.wrapping_sub(rhs);
                    self.set_nz(d);
                }
                0xC8 => {
                    // CMP X, #imm
                    let imm = self.fetch();
                    self.c_flag = self.x >= imm;
                    let d = self.x.wrapping_sub(imm);
                    self.set_nz(d);
                }
                0xF0 => {
                    // BEQ rel8
                    let rel = self.fetch() as i8;
                    if self.z_flag {
                        self.pc = self.pc.wrapping_add(rel as i16 as u16);
                    }
                }
                0xD0 => {
                    // BNE rel8
                    let rel = self.fetch() as i8;
                    if !self.z_flag {
                        self.pc = self.pc.wrapping_add(rel as i16 as u16);
                    }
                }
                0x2F => {
                    // BRA rel8
                    let rel = self.fetch() as i8;
                    self.pc = self.pc.wrapping_add(rel as i16 as u16);
                }
                0x5F => {
                    // JMP !abs
                    let lo = self.fetch();
                    let hi = self.fetch();
                    self.pc = u16::from_le_bytes([lo, hi]);
                }
                _ => {
                    let _ = (self.y, self.sp);
                    break;
                }
            }
        }
    }
}
