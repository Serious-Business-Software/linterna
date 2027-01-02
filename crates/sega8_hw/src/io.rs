//! Sega Master System and Game Gear controller I/O ports (`0xDC`, `0xDD`, and Game Gear `0x00`).

/// Active-high button state for one controller; translated to active-low hardware bits on port reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Controller {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub btn1: bool,
    pub btn2: bool,
    /// Game Gear dedicated Start button (I/O port `0x00` bit 7, active low).
    pub start: bool,
}

#[derive(Clone, Debug, Default)]
pub struct IoPorts {
    pub p1: Controller,
    pub p2: Controller,
    /// Game Gear export/overseas flag (port `0x00` bit 6: 1 = export, 0 = Japan).
    pub export_region: bool,
    /// Master System pause button (triggers NMI on `0x0066`).
    pub sms_pause_nmi: bool,
    /// Master System 1 console Reset button (port `0xDD` bit 4, active low; absent on SMS II).
    pub sms_reset: bool,
}

impl IoPorts {
    pub fn new() -> Self {
        Self {
            p1: Controller::default(),
            p2: Controller::default(),
            export_region: true,
            sms_pause_nmi: false,
            sms_reset: false,
        }
    }

    /// Reads port `0xDC` (Player 1 D-Pad + Buttons 1/2 in bits 0..5, Player 2 Up/Down in bits 6..7).
    pub fn read_dc(&self) -> u8 {
        let mut v = 0xFFu8;
        if self.p1.up {
            v &= !0x01;
        }
        if self.p1.down {
            v &= !0x02;
        }
        if self.p1.left {
            v &= !0x04;
        }
        if self.p1.right {
            v &= !0x08;
        }
        if self.p1.btn1 {
            v &= !0x10;
        }
        if self.p1.btn2 {
            v &= !0x20;
        }
        if self.p2.up {
            v &= !0x40;
        }
        if self.p2.down {
            v &= !0x80;
        }
        v
    }

    /// Reads port `0xDD` (Player 2 Left/Right/Btn1/Btn2 in bits 0..3, SMS 1 Reset in bit 4; bits 5..7 high).
    pub fn read_dd(&self) -> u8 {
        let mut v = 0xFFu8;
        if self.p2.left {
            v &= !0x01;
        }
        if self.p2.right {
            v &= !0x02;
        }
        if self.p2.btn1 {
            v &= !0x04;
        }
        if self.p2.btn2 {
            v &= !0x08;
        }
        if self.sms_reset {
            v &= !0x10;
        }
        v
    }

    /// Reads Game Gear port `0x00` (bit 7 = Start active low, bit 6 = region, bit 5 = NTSC).
    pub fn read_gg_start(&self) -> u8 {
        let mut v = 0xDFu8; // bit 5 = 0 (NTSC)
        if !self.export_region {
            v &= !0x40;
        }
        if self.p1.start {
            v &= !0x80;
        }
        v
    }
}
