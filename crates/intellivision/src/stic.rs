//! Authentic Mattel Intellivision STIC (AY-3-8900) and AY-3-8914 PSG hardware register structures.

/// Logical screen width in STIC pixels (`20` cards of `8` pixels).
pub const SCREEN_WIDTH: usize = 160;
/// Logical screen height in STIC pixels (`12` cards of `8` pixels; 192 NTSC scanlines doubled).
pub const SCREEN_HEIGHT: usize = 96;
/// Number of card columns in BACKTAB.
pub const BACKTAB_COLS: usize = 20;
/// Number of card rows in BACKTAB.
pub const BACKTAB_ROWS: usize = 12;
/// Total 16-bit card words in BACKTAB (`$0200..=$02EF`).
pub const BACKTAB_CARDS: usize = BACKTAB_COLS * BACKTAB_ROWS;
/// Total 8x8 1bpp cards in GRAM (`$3800..=$39FF`).
pub const GRAM_CARDS: usize = 64;
/// Total hardware Movable Objects (MOBs) supported by the STIC (`$0000..=$0017`).
pub const MOB_COUNT: usize = 8;
/// Hardware STIC MOB X register offset corresponding to left screen pixel `x = 0`.
pub const MOB_X_OFFSET: i32 = 8;
/// Hardware STIC MOB Y register offset corresponding to top screen pixel `y = 0`.
pub const MOB_Y_OFFSET: i32 = 8;
/// Number of 16-bit words in [`HardwareFrameWords`].
pub const HARDWARE_FRAME_WORD_COUNT: usize = 797;

/// STIC background display mode, selected during VBlank via `$0021` (read = Color Stack, write = FG/BG).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SticMode {
    /// Color Stack mode (`$0021` read): supports all 256 GROM cards, all 64 GRAM cards, all 16 FG colors, and a
    /// 4-entry circular background Color Stack (`$0028..=$002B`) advanced by BACKTAB bit 13 (`0x2000`).
    #[default]
    ColorStack,
    /// Foreground/Background mode (`$0021` write): per-card BG color (16 colors) and FG color (8 primary colors),
    /// restricted to card numbers `0..=63`.
    FgBg,
}

/// Encodes a 16-bit BACKTAB word in Color Stack mode.
pub const fn encode_color_stack_card(card: u8, gram: bool, fg: u8, advance: bool) -> u16 {
    let fg_lo = (fg & 0x07) as u16;
    let fg_hi = ((fg as u16) & 0x08) << 9; // bit 12
    let card_bits = if gram {
        ((card & 0x3F) as u16) << 3
    } else {
        (card as u16) << 3
    };
    let gram_bit = if gram { 0x0800 } else { 0 };
    let adv_bit = if advance { 0x2000 } else { 0 };
    adv_bit | fg_hi | gram_bit | card_bits | fg_lo
}

/// Decodes a Color Stack mode BACKTAB word into `(card, gram, fg, advance)`.
pub const fn decode_color_stack_card(word: u16) -> (u8, bool, u8, bool) {
    let advance = (word & 0x2000) != 0;
    let gram = (word & 0x0800) != 0;
    let fg = ((word & 0x0007) | ((word >> 9) & 0x0008)) as u8;
    let card = if gram {
        ((word >> 3) & 0x003F) as u8
    } else {
        ((word >> 3) & 0x00FF) as u8
    };
    (card, gram, fg, advance)
}

/// Encodes a 16-bit BACKTAB word in Foreground/Background mode (`fg` in `0..=7`, `bg` in `0..=15`, `card` in `0..=63`).
pub const fn encode_fgbg_card(card: u8, gram: bool, fg: u8, bg: u8) -> u16 {
    let fg_bits = (fg & 0x07) as u16;
    let card_bits = ((card & 0x3F) as u16) << 3;
    let bg_b0_b1 = ((bg & 0x03) as u16) << 9;
    let gram_bit = if gram { 0x0800 } else { 0 };
    let bg_b3 = ((bg as u16) & 0x08) << 9; // bit 12
    let bg_b2 = ((bg as u16) & 0x04) << 11; // bit 13
    bg_b2 | bg_b3 | gram_bit | bg_b0_b1 | card_bits | fg_bits
}

/// Decodes a Foreground/Background mode BACKTAB word into `(card, gram, fg, bg)`.
pub const fn decode_fgbg_card(word: u16) -> (u8, bool, u8, u8) {
    let fg = (word & 0x0007) as u8;
    let card = ((word >> 3) & 0x003F) as u8;
    let gram = (word & 0x0800) != 0;
    let bg = (((word >> 9) & 0x0003) | ((word >> 11) & 0x0004) | ((word >> 9) & 0x0008)) as u8;
    (card, gram, fg, bg)
}

/// One hardware STIC Movable Object (MOB), corresponding to `$0000+i` (X), `$0008+i` (Y), and `$0010+i` (Attr).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mob {
    /// Bit 9 (`0x0200`) of X register (`VISB`). Note STIC also treats `X == 0` as inactive.
    pub visible: bool,
    /// Bit 8 (`0x0100`) of X register (`INTR` collision enable).
    pub interact: bool,
    /// Bit 10 (`0x0400`) of X register (`XSIZE`: `false` = 8 px wide, `true` = 16 px wide).
    pub double_width: bool,
    /// Logical top-left screen X (`-8..=247`), encoded into hardware X bits `0..=7` as `(screen_x + 8).clamp(0, 255)`.
    pub screen_x: i16,
    /// Logical top-left screen Y (`-8..=119`), encoded into hardware Y bits `0..=6` as `(screen_y + 8).clamp(0, 127)`.
    pub screen_y: i16,
    /// Bit 7 (`0x0080`) of Y register (`YRES`: `false` = 8-row single card, `true` = 16-row even/odd card pair).
    pub double_y_res: bool,
    /// Bits `8..=9` (`YSIZE4:YSIZE2`) of Y register: `0` = half height (4 px), `1` = 1x normal (8 px),
    /// `2` = 2x height (16 px), `3` = 4x height (32 px).
    pub y_mag: u8,
    /// Bit 10 (`0x0400`) of Y register (`XFLIP`).
    pub flip_x: bool,
    /// Bit 11 (`0x0800`) of Y register (`YFLIP`).
    pub flip_y: bool,
    /// Bit 13 (`0x2000`) of Attribute register (`PRIO`: `true` draws behind background card foreground pixels).
    pub behind_background: bool,
    /// Bit 11 (`0x0800`) of Attribute register (`GRAM`: `true` = GRAM `0..=63`, `false` = GROM `0..=255`).
    pub gram: bool,
    /// Card index (`0..=63` when `gram`, `0..=255` when GROM).
    pub card: u8,
    /// 4-bit STIC foreground color (`0..=15`).
    pub color: u8,
}

impl Default for Mob {
    fn default() -> Self {
        Mob {
            visible: false,
            interact: false,
            double_width: false,
            screen_x: -8,
            screen_y: -8,
            double_y_res: false,
            y_mag: 1,
            flip_x: false,
            flip_y: false,
            behind_background: false,
            gram: false,
            card: 0,
            color: 0,
        }
    }
}

impl Mob {
    /// Encodes this MOB into its authentic 14-bit STIC `(x_reg, y_reg, attr_reg)` hardware register triple.
    pub fn to_registers(self) -> (u16, u16, u16) {
        let hw_x = (i32::from(self.screen_x) + MOB_X_OFFSET).clamp(0, 255) as u16;
        let hw_y = (i32::from(self.screen_y) + MOB_Y_OFFSET).clamp(0, 127) as u16;

        let x_reg = hw_x
            | if self.interact { 0x0100 } else { 0 }
            | if self.visible { 0x0200 } else { 0 }
            | if self.double_width { 0x0400 } else { 0 };

        let y_reg = hw_y
            | if self.double_y_res { 0x0080 } else { 0 }
            | (u16::from(self.y_mag & 0x03) << 8)
            | if self.flip_x { 0x0400 } else { 0 }
            | if self.flip_y { 0x0800 } else { 0 };

        let card_bits = if self.gram {
            u16::from(self.card & 0x3F) << 3
        } else {
            u16::from(self.card) << 3
        };
        let fg_lo = u16::from(self.color & 0x07);
        let fg_hi = u16::from(self.color & 0x08) << 9;
        let attr_reg = fg_lo
            | card_bits
            | if self.gram { 0x0800 } else { 0 }
            | fg_hi
            | if self.behind_background { 0x2000 } else { 0 };

        (x_reg, y_reg, attr_reg)
    }

    /// Decodes an authentic 14-bit STIC `(x_reg, y_reg, attr_reg)` triple back into a [`Mob`].
    pub fn from_registers(x_reg: u16, y_reg: u16, attr_reg: u16) -> Mob {
        let hw_x = (x_reg & 0x00FF) as i16;
        let hw_y = (y_reg & 0x007F) as i16;
        let gram = (attr_reg & 0x0800) != 0;
        let card = if gram {
            ((attr_reg >> 3) & 0x003F) as u8
        } else {
            ((attr_reg >> 3) & 0x00FF) as u8
        };
        let color = ((attr_reg & 0x0007) | ((attr_reg >> 9) & 0x0008)) as u8;
        Mob {
            visible: (x_reg & 0x0200) != 0,
            interact: (x_reg & 0x0100) != 0,
            double_width: (x_reg & 0x0400) != 0,
            screen_x: hw_x - (MOB_X_OFFSET as i16),
            screen_y: hw_y - (MOB_Y_OFFSET as i16),
            double_y_res: (y_reg & 0x0080) != 0,
            y_mag: ((y_reg >> 8) & 0x0003) as u8,
            flip_x: (y_reg & 0x0400) != 0,
            flip_y: (y_reg & 0x0800) != 0,
            behind_background: (attr_reg & 0x2000) != 0,
            gram,
            card,
            color,
        }
    }
}

/// 14-register state of the AY-3-8914 Programmable Sound Generator (`$01F0..=$01FD`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PsgState {
    /// Raw 8-bit registers `$01F0..=$01FD`.
    pub regs: [u8; 14],
}

impl Default for PsgState {
    fn default() -> Self {
        let mut regs = [0u8; 14];
        // Register 8 ($01F8) mixer is active-low: bits 0..5 = 1 disables all tone & noise outputs.
        regs[8] = 0x3F;
        PsgState { regs }
    }
}

impl PsgState {
    /// Configures a pure tone on channel `ch` (`0..=2` for A/B/C) with 12-bit `period` (`1..=0x0FFF`) and 4-bit `volume`.
    pub fn set_tone(&mut self, ch: usize, period: u16, volume: u8) {
        if ch >= 3 {
            return;
        }
        let clamped = period & 0x0FFF;
        self.regs[ch] = (clamped & 0xFF) as u8;
        self.regs[4 + ch] = ((clamped >> 8) & 0x0F) as u8;
        self.regs[11 + ch] = volume & 0x0F;
        if volume & 0x0F > 0 && clamped > 0 {
            self.regs[8] &= !(1u8 << ch);
        } else {
            self.regs[8] |= 1u8 << ch;
        }
    }

    /// Enables the shared 5-bit noise generator (`period` `0..=31`) mixed into channel `ch` (`0..=2`) at `volume`.
    pub fn set_noise(&mut self, ch: usize, noise_period: u8, volume: u8) {
        if ch >= 3 {
            return;
        }
        self.regs[9] = noise_period & 0x1F;
        self.regs[11 + ch] = volume & 0x0F;
        if volume & 0x0F > 0 {
            self.regs[8] &= !(1u8 << (ch + 3));
        } else {
            self.regs[8] |= 1u8 << (ch + 3);
        }
    }

    /// Mutes both tone and noise on channel `ch` (`0..=2`).
    pub fn mute_channel(&mut self, ch: usize) {
        if ch >= 3 {
            return;
        }
        self.regs[8] |= (1u8 << ch) | (1u8 << (ch + 3));
        self.regs[11 + ch] = 0;
    }

    /// Returns the 12-bit tone period `(high << 8) | low` for channel `ch` (`0..=2`).
    pub const fn channel_period(&self, ch: usize) -> u16 {
        if ch >= 3 {
            return 0;
        }
        (self.regs[ch] as u16) | (((self.regs[4 + ch] & 0x0F) as u16) << 8)
    }

    /// Returns the 4-bit amplitude (`0..=15`) for channel `ch` (`0..=2`).
    pub const fn channel_volume(&self, ch: usize) -> u8 {
        if ch >= 3 {
            return 0;
        }
        self.regs[11 + ch] & 0x0F
    }

    /// Returns whether tone output is enabled (active-low bit `ch` == 0 in `$01F8`) for channel `ch` (`0..=2`).
    pub const fn tone_enabled(&self, ch: usize) -> bool {
        ch < 3 && (self.regs[8] & (1u8 << ch)) == 0
    }

    /// Returns whether noise output is enabled (active-low bit `ch + 3` == 0 in `$01F8`) for channel `ch` (`0..=2`).
    pub const fn noise_enabled(&self, ch: usize) -> bool {
        ch < 3 && (self.regs[8] & (1u8 << (ch + 3))) == 0
    }

    /// Returns the 5-bit noise period (`$01F9`, `0..=31`).
    pub const fn noise_period(&self) -> u8 {
        self.regs[9] & 0x1F
    }
}

/// Complete hardware frame state ready for VBlank transfer to STIC, GRAM, BACKTAB, and AY-3-8914 PSG.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SticFrame {
    pub mode: SticMode,
    pub border: u8,
    pub color_stack: [u8; 4],
    pub delay_x: u8,
    pub delay_y: u8,
    pub border_ext: u8,
    pub backtab: [u16; BACKTAB_CARDS],
    pub gram: [[u8; 8]; GRAM_CARDS],
    pub gram_used: u8,
    pub gram_dirty: u64,
    pub mobs: [Mob; MOB_COUNT],
    pub psg: PsgState,
}

impl Default for SticFrame {
    fn default() -> Self {
        Self::new(SticMode::ColorStack)
    }
}

impl SticFrame {
    /// Creates a blank frame in `mode` with black border and Color Stack.
    pub fn new(mode: SticMode) -> Self {
        SticFrame {
            mode,
            border: 0,
            color_stack: [0; 4],
            delay_x: 0,
            delay_y: 0,
            border_ext: 0,
            backtab: [0; BACKTAB_CARDS],
            gram: [[0; 8]; GRAM_CARDS],
            gram_used: 0,
            gram_dirty: 0,
            mobs: [Mob::default(); MOB_COUNT],
            psg: PsgState::default(),
        }
    }

    /// Serializes this frame into fixed-offset 16-bit words for direct CP1610 VBlank DMA/block copy.
    pub fn write_hardware_words(&self, out: &mut HardwareFrameWords) {
        for (i, mob) in self.mobs.iter().enumerate() {
            let (rx, ry, ra) = mob.to_registers();
            out.mob_x[i] = rx;
            out.mob_y[i] = ry;
            out.mob_attr[i] = ra;
        }
        for (i, &c) in self.color_stack.iter().enumerate() {
            out.color_stack[i] = u16::from(c & 0x0F);
        }
        out.border = u16::from(self.border & 0x0F);
        out.mode = match self.mode {
            SticMode::ColorStack => 0,
            SticMode::FgBg => 1,
        };
        out.gram_count = u16::from(self.gram_used.min(GRAM_CARDS as u8));
        for (i, &reg) in self.psg.regs.iter().enumerate() {
            out.psg[i] = u16::from(reg);
        }
        out.backtab.copy_from_slice(&self.backtab);
        let count = usize::from(out.gram_count);
        for card in 0..count {
            for row in 0..8 {
                out.gram[card * 8 + row] = u16::from(self.gram[card][row]);
            }
        }
        for idx in (count * 8)..(GRAM_CARDS * 8) {
            out.gram[idx] = 0;
        }
    }

    /// Reconstructs a [`SticFrame`] from [`HardwareFrameWords`].
    pub fn from_hardware_words(words: &HardwareFrameWords) -> Self {
        let mode = if words.mode == 0 {
            SticMode::ColorStack
        } else {
            SticMode::FgBg
        };
        let mut frame = SticFrame::new(mode);
        for i in 0..MOB_COUNT {
            frame.mobs[i] = Mob::from_registers(words.mob_x[i], words.mob_y[i], words.mob_attr[i]);
        }
        for i in 0..4 {
            frame.color_stack[i] = (words.color_stack[i] & 0x0F) as u8;
        }
        frame.border = (words.border & 0x0F) as u8;
        let used = (words.gram_count as usize).min(GRAM_CARDS);
        frame.gram_used = used as u8;
        frame.gram_dirty = if used == 64 {
            u64::MAX
        } else if used == 0 {
            0
        } else {
            (1u64 << used) - 1
        };
        for i in 0..14 {
            frame.psg.regs[i] = (words.psg[i] & 0xFF) as u8;
        }
        frame.backtab.copy_from_slice(&words.backtab);
        for card in 0..GRAM_CARDS {
            for row in 0..8 {
                frame.gram[card][row] = (words.gram[card * 8 + row] & 0xFF) as u8;
            }
        }
        frame
    }
}

/// Fixed-layout 16-bit word bridge (`797` words) placed in 16-bit Cartridge RAM for zero-unpacking CP1610 VBlank copy.
#[repr(C, align(2))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HardwareFrameWords {
    /// Words `0..8` -> STIC `$0000..=$0007`
    pub mob_x: [u16; MOB_COUNT],
    /// Words `8..16` -> STIC `$0008..=$000F`
    pub mob_y: [u16; MOB_COUNT],
    /// Words `16..24` -> STIC `$0010..=$0017`
    pub mob_attr: [u16; MOB_COUNT],
    /// Words `24..28` -> STIC `$0028..=$002B`
    pub color_stack: [u16; 4],
    /// Word `28` -> STIC `$002C`
    pub border: u16,
    /// Word `29` -> `0` = Color Stack (`MVI $0021`), `1` = FG/BG (`MVO $0021`)
    pub mode: u16,
    /// Word `30` -> number of active GRAM cards (`0..=64`) to upload to `$3800..`
    pub gram_count: u16,
    /// Words `31..45` -> AY-3-8914 PSG `$01F0..=$01FD`
    pub psg: [u16; 14],
    /// Words `45..285` -> System RAM BACKTAB `$0200..=$02EF`
    pub backtab: [u16; BACKTAB_CARDS],
    /// Words `285..797` -> GRAM `$3800..=$39FF` (1 byte per 16-bit word)
    pub gram: [u16; GRAM_CARDS * 8],
}

impl Default for HardwareFrameWords {
    fn default() -> Self {
        let mut psg = [0u16; 14];
        psg[8] = 0x3F;
        HardwareFrameWords {
            mob_x: [0; MOB_COUNT],
            mob_y: [0; MOB_COUNT],
            mob_attr: [0; MOB_COUNT],
            color_stack: [0; 4],
            border: 0,
            mode: 0,
            gram_count: 0,
            psg,
            backtab: [0; BACKTAB_CARDS],
            gram: [0; GRAM_CARDS * 8],
        }
    }
}
