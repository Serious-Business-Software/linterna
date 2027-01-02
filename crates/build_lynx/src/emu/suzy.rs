//! Suzy 16 MHz math coprocessor (16x16 multiply, unsigned 32/16 divide) and SCB sprite blitter.

use super::display::{BYTES_PER_LINE, Display, SCREEN_H, SCREEN_W};
use super::memory::Memory;

fn set_u16_byte(reg: &mut u16, hi: bool, value: u8) {
    // On Suzy, writing the low byte of a 16-bit register clears the high byte (Epyx manual / Handy).
    *reg = if hi {
        (*reg & 0x00FF) | (u16::from(value) << 8)
    } else {
        u16::from(value)
    };
}

fn set_i16_byte(reg: &mut i16, hi: bool, value: u8) {
    let mut v = *reg as u16;
    set_u16_byte(&mut v, hi, value);
    *reg = v as i16;
}
#[derive(Clone, Debug, Default)]
pub struct Suzy {
    pub hoff: i16,
    pub voff: i16,
    pub vidbas: u16,
    pub scbnext: u16,
    pub sprsys_ctrl: u8,
    pub math_warning: bool,
    pub math_carry: bool,
    pub math_d: u16,            // $FC52-$FC53 (mul B / div quotient lo)
    pub math_b: u16,            // $FC54-$FC55 (mul A / div quotient hi)
    pub math_m: u16,            // $FC56-$FC57 (div divisor)
    pub math_e_h: u32,          // $FC60-$FC63 (mul product / div dividend)
    pub math_rem: u16,          // $FC6C-$FC6D (div remainder)
    pub sprite_busy_ticks: u64, // SPRSYS bit 0 (SPRITEWORKING)
    pub math_busy_ticks: u64,   // SPRSYS bit 7 (MATHWORKING)
    pub total_blit_ticks: u64,
    pub sprites_drawn: u64,
    pub busy_write_faults: u64,
    pub busy_read_faults: u64,
    pub unsupported_sprite_faults: u64,
    pub missing_sprinit_faults: u64,
    pub sprinit: u8,       // SPRINIT ($FC83; $F3 required before first sprite)
    pub bus_enabled: bool, // SUZYBUSEN ($FC90 bit 0; false on reset)
    pub joystick: u8,      // $FCB0 (active high)
    pub switches: u8,      // $FCB1 (bit 0 = Pause, active high)
}

impl Suzy {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_busy(&self) -> bool {
        (self.sprite_busy_ticks | self.math_busy_ticks) != 0
    }
    pub fn advance(&mut self, ticks: u64) {
        self.advance_sprites(ticks);
        self.advance_math(ticks);
    }
    pub fn advance_sprites(&mut self, ticks: u64) {
        self.sprite_busy_ticks = self.sprite_busy_ticks.saturating_sub(ticks);
    }
    pub fn advance_math(&mut self, ticks: u64) {
        self.math_busy_ticks = self.math_busy_ticks.saturating_sub(ticks);
    }

    pub fn read_reg(&self, addr: u16) -> u8 {
        if self.math_busy_ticks > 0
            && matches!(addr, 0xFC52..=0xFC55 | 0xFC60..=0xFC63 | 0xFC6C..=0xFC6D)
        {
            return 0xFF;
        }
        let hi = (addr & 1) != 0;
        let get16 = |r: u16| if hi { (r >> 8) as u8 } else { r as u8 };
        match addr {
            0xFC08..=0xFC09 => get16(self.vidbas),
            0xFC10..=0xFC11 => get16(self.scbnext),
            0xFC52..=0xFC53 => get16(self.math_d),
            0xFC54..=0xFC55 => get16(self.math_b),
            0xFC56..=0xFC57 => get16(self.math_m),
            0xFC60..=0xFC63 => self.math_e_h.to_le_bytes()[usize::from(addr - 0xFC60)],
            0xFC6C..=0xFC6D => get16(self.math_rem),
            0xFC92 => {
                u8::from(self.sprite_busy_ticks > 0)
                    | (u8::from(self.math_carry) << 5)
                    | (u8::from(self.math_warning) << 6)
                    | (u8::from(self.math_busy_ticks > 0) << 7)
            }
            0xFCB0 => self.joystick,
            0xFCB1 => self.switches,
            _ => 0xFF,
        }
    }

    /// Reads a Suzy register on the CPU bus, counting reads of math results while `MATHWORKING` is set.
    pub fn read_reg_bus(&mut self, addr: u16) -> u8 {
        if self.math_busy_ticks > 0
            && matches!(addr, 0xFC52..=0xFC55 | 0xFC60..=0xFC63 | 0xFC6C..=0xFC6D)
        {
            self.busy_read_faults += 1;
            return 0xFF;
        }
        self.read_reg(addr)
    }

    /// Writes a Suzy register (`$FC00-$FCFF`). Returns `true` if `SPRGO` (`$FC91`) triggered blitting.
    pub fn write_reg(&mut self, addr: u16, value: u8) -> bool {
        if self.is_busy() && addr != 0xFC90 {
            self.busy_write_faults += 1;
            return false;
        }
        let hi = (addr & 1) != 0;
        match addr {
            0xFC04..=0xFC05 => set_i16_byte(&mut self.hoff, hi, value),
            0xFC06..=0xFC07 => set_i16_byte(&mut self.voff, hi, value),
            0xFC08..=0xFC09 => set_u16_byte(&mut self.vidbas, hi, value),
            0xFC10..=0xFC11 => set_u16_byte(&mut self.scbnext, hi, value),
            0xFC52..=0xFC53 => set_u16_byte(&mut self.math_d, hi, value),
            0xFC54..=0xFC55 => {
                set_u16_byte(&mut self.math_b, hi, value);
                if hi {
                    self.run_multiply();
                }
            }
            0xFC56..=0xFC57 => set_u16_byte(&mut self.math_m, hi, value),
            0xFC60..=0xFC63 => {
                let mut b = self.math_e_h.to_le_bytes();
                let idx = usize::from(addr - 0xFC60);
                b[idx] = value;
                if !hi {
                    b[idx + 1] = 0;
                }
                self.math_e_h = u32::from_le_bytes(b);
                if addr == 0xFC63 {
                    self.run_divide();
                }
            }
            0xFC83 => self.sprinit = value,
            0xFC90 => self.bus_enabled = (value & 0x01) != 0,
            0xFC91 if (value & 0x01) != 0 && self.bus_enabled => {
                if self.sprinit != 0xF3 {
                    self.missing_sprinit_faults += 1;
                }
                return true;
            }
            0xFC92 => self.sprsys_ctrl = value,
            _ => {}
        }
        false
    }

    fn run_multiply(&mut self) {
        (self.math_warning, self.math_carry) = (false, false);
        self.math_e_h = if (self.sprsys_ctrl & 0x80) != 0 {
            let (na, nb) = ((self.math_b & 0x8000) != 0, (self.math_d & 0x8000) != 0);
            let a = if na {
                self.math_b.wrapping_neg()
            } else {
                self.math_b
            };
            let b = if nb {
                self.math_d.wrapping_neg()
            } else {
                self.math_d
            };
            let m = u32::from(a).wrapping_mul(u32::from(b));
            if (na ^ nb) && self.math_b != 0x8000 && self.math_d != 0x8000 {
                m.wrapping_neg()
            } else {
                m
            }
        } else {
            u32::from(self.math_b) * u32::from(self.math_d)
        };
        self.math_busy_ticks += 44;
    }

    fn run_divide(&mut self) {
        if self.math_m == 0 {
            (self.math_d, self.math_b, self.math_rem) = (0xFFFF, 0xFFFF, 0);
            (self.math_warning, self.math_carry) = (true, true);
        } else {
            let q = self.math_e_h / u32::from(self.math_m);
            (self.math_d, self.math_b) = (q as u16, (q >> 16) as u16);
            self.math_rem = (self.math_e_h % u32::from(self.math_m)) as u16;
            (self.math_warning, self.math_carry) = (false, false);
        }
        let leading_zeros = u64::from(self.math_m.leading_zeros());
        self.math_busy_ticks += 176 + 14 * leading_zeros;
    }

    /// Walks the linked SCB chain from `scbnext`, blitting 4bpp literal or packed sprites into DRAM.
    /// Ends when the high byte of `next_scb` is 0 (matching real Suzy hardware).
    /// Tracks elapsed blit ticks against the VBlank window (`3 * 2544` ticks when `in_vblank` is true).
    pub fn run_sprite_engine(
        &mut self,
        mem: &mut Memory,
        disp: &mut Display,
        in_vblank: bool,
    ) -> u64 {
        let vblank_limit = if in_vblank { 3 * 2_544 } else { 0 };
        self.run_sprite_engine_with_vblank(mem, disp, vblank_limit)
    }

    /// Walks the linked SCB chain using the exact remaining VBlank master ticks from Mikey
    /// so blits starting partway through VBlank flag tearing as soon as they spill into active display.
    pub fn run_sprite_engine_with_vblank(
        &mut self,
        mem: &mut Memory,
        disp: &mut Display,
        vblank_limit: u64,
    ) -> u64 {
        let (mut ticks, mut ptr) = (0u64, self.scbnext);
        let (mut hsize, mut vsize, mut pen) = (0x0100u16, 0x0100u16, [0u8; 16]);
        for _ in 0..1024 {
            if (ptr & 0xFF00) == 0 {
                break;
            }
            ticks += 200;
            let (ctl0, ctl1) = (mem.read_dram(ptr), mem.read_dram(ptr.wrapping_add(1)));
            let next = mem.read_dram_u16(ptr.wrapping_add(3));
            let data = mem.read_dram_u16(ptr.wrapping_add(5));
            let hpos = (mem.read_dram_u16(ptr.wrapping_add(7)) as i16).wrapping_sub(self.hoff);
            let vpos = (mem.read_dram_u16(ptr.wrapping_add(9)) as i16).wrapping_sub(self.voff);
            let reload = (ctl1 >> 4) & 0x03;
            let mut off = 11u16;
            if reload >= 1 {
                hsize = mem.read_dram_u16(ptr.wrapping_add(off));
                vsize = mem.read_dram_u16(ptr.wrapping_add(off + 2));
                off += 4;
            }
            if reload >= 2 {
                self.unsupported_sprite_faults += 1;
            }
            off += match reload {
                2 => 4,
                3 => 6,
                _ => 0,
            };
            if (ctl1 & 0x08) == 0 {
                for i in 0..8 {
                    let b = mem.read_dram(ptr.wrapping_add(off + i as u16));
                    pen[i * 2] = b >> 4;
                    pen[i * 2 + 1] = b & 0x0F;
                }
            }
            if (ctl1 & 0x04) == 0 && data != 0 {
                let stype = ctl0 & 0x07;
                if (ctl0 >> 6) != 3
                    || (ctl0 & 0x30) != 0
                    || (ctl1 & 0x03) != 0
                    || !matches!(stype, 0 | 1 | 4)
                {
                    self.unsupported_sprite_faults += 1;
                }
                let (opaque, literal) = (stype <= 1, (ctl1 & 0x80) != 0);
                let (blit, quad_fault) = self.blit_sprite(
                    mem,
                    disp,
                    ticks,
                    vblank_limit,
                    (data, hpos, vpos, hsize, vsize),
                    &pen,
                    (opaque, literal),
                );
                ticks += blit;
                if quad_fault {
                    self.unsupported_sprite_faults += 1;
                }
                self.sprites_drawn += 1;
            }
            ptr = next;
        }
        self.scbnext = 0;
        self.sprite_busy_ticks += ticks;
        self.total_blit_ticks += ticks;
        ticks
    }

    #[allow(clippy::too_many_arguments)]
    fn blit_sprite(
        &self,
        mem: &mut Memory,
        disp: &mut Display,
        base_ticks: u64,
        vblank_limit: u64,
        geom: (u16, i16, i16, u16, u16),
        pen: &[u8; 16],
        flags: (bool, bool),
    ) -> (u64, bool) {
        let (mut data, hpos, vpos, hsize, vsize) = geom;
        let (opaque, literal) = flags;
        let (mut ticks, mut y_acc) = (0u64, i32::from(vpos) << 8);
        let (vstep, hstep) = (i32::from(vsize.max(1)), i32::from(hsize.max(1)));
        let cost_per_px: u64 = if opaque { 4 } else { 6 };
        let mut row = Vec::with_capacity(SCREEN_W);
        let mut quad_fault = false;
        for _ in 0..SCREEN_H * 2 {
            let len = mem.read_dram(data);
            if len == 0 {
                break;
            }
            if len == 1 {
                quad_fault = true;
                break;
            }
            row.clear();
            let end = data.wrapping_add(u16::from(len));
            decode_row(mem, data.wrapping_add(1), end, literal, &mut row);
            let (y0, y1) = (y_acc >> 8, (y_acc + vstep) >> 8);
            for py in y0..y1 {
                if !(0..SCREEN_H as i32).contains(&py) {
                    continue;
                }
                let mut x_acc = i32::from(hpos) << 8;
                for &idx in &row {
                    let (x0, x1) = (x_acc >> 8, (x_acc + hstep) >> 8);
                    let color = pen[usize::from(idx & 0x0F)];
                    if opaque || color != 0 {
                        for px in x0..x1 {
                            if (0..SCREEN_W as i32).contains(&px) {
                                let off = py as usize * BYTES_PER_LINE + (px as usize / 2);
                                let addr = self.vidbas.wrapping_add(off as u16);
                                let cur_vb = base_ticks + ticks < vblank_limit;
                                disp.check_dram_write(addr, cur_vb);
                                let old = mem.read_dram(addr);
                                let new = if (px & 1) == 0 {
                                    (old & 0x0F) | (color << 4)
                                } else {
                                    (old & 0xF0) | (color & 0x0F)
                                };
                                mem.write_dram(addr, new);
                                ticks += cost_per_px;
                            }
                        }
                    }
                    x_acc += hstep;
                }
            }
            y_acc += vstep;
            data = end;
        }
        (ticks, quad_fault)
    }
}

fn decode_row(mem: &Memory, mut cur: u16, end: u16, literal: bool, out: &mut Vec<u8>) {
    if literal {
        while cur != end {
            let b = mem.read_dram(cur);
            out.push(b >> 4);
            out.push(b & 0x0F);
            cur = cur.wrapping_add(1);
        }
        return;
    }
    let (mut pos, total) = (0usize, usize::from(end.wrapping_sub(cur)) * 8);
    let read_bits = |p: &mut usize, n: usize| -> Option<u8> {
        (*p + n <= total).then(|| {
            let mut v = 0u8;
            for _ in 0..n {
                let b = mem.read_dram(cur.wrapping_add((*p / 8) as u16));
                v = (v << 1) | ((b >> (7 - (*p % 8))) & 1);
                *p += 1;
            }
            v
        })
    };
    while let Some(hdr) = read_bits(&mut pos, 5).filter(|&h| h != 0) {
        let count = usize::from((hdr & 0x0F) + 1);
        if (hdr & 0x10) != 0 {
            out.extend((0..count).filter_map(|_| read_bits(&mut pos, 4)));
        } else if let Some(px) = read_bits(&mut pos, 4) {
            out.extend(core::iter::repeat_n(px, count));
        }
    }
}
