//! The machine code around the game: what runs at power-on, in every VBlank, between the steps of the game, and when
//! the game stops.
//!
//! The game leaves what the next refresh shows in a block of its memory (see [`SHOW`]). Once a step is done the VBlank
//! handler sends the block's list of transfers, as much of it in each VBlank as the PPU takes before it draws again,
//! and the game goes on when all of it has been sent.

use crate::asm::{Code, Ins, Label, Target};
use crate::codegen::MEMORY;
use crate::frames::{Frames, RESULT, STACK_TOP};
use crate::rom::Rom;
use crate::spc_driver::{SPC_DRIVER_ARAM_ADDR, build_spc_driver_blob};
use anyhow::Result;

/// Where the block that the game shows has what, in bytes. All of it is words.
pub mod show {
    /// How many transfers there are.
    pub const TRANSFERS: u32 = 0;
    /// The scroll positions of BG1 and BG3, each across and down.
    pub const SCROLL: u32 = 2;
    /// How many sound commands there are, and up to four of them.
    pub const SOUNDS: u32 = 10;
    /// Not zero when the saves have to go to the cartridge.
    pub const SAVE: u32 = 28;
    /// The transfers, each the address of the source (4 bytes), where it goes and how many bytes it has. The
    /// destination is a word address in VRAM, or [`CGRAM`] plus a colour, or [`OAM`] plus a word.
    pub const LIST: u32 = 32;
    pub const CGRAM: u16 = 0x8000;
    pub const OAM: u16 = 0xC000;
}

/// Where the battery keeps memory, and how much.
pub const BATTERY: u32 = 0x70_0000;
pub const BATTERY_BYTES: u32 = snes::DEFAULT_SRAM_BYTES as u32;

/// The variables of the kernel, in a page of work RAM that no function of the game uses.
pub const PAGE: u32 = 0x1F00;
/// How many steps of the game are done.
pub const STEPS: u32 = PAGE + 0x20;
/// The number of the trap that stopped the game and where that was.
pub const TRAP: u32 = PAGE + 0x30;

/// What the stack pointer of the CPU has to be at least when a function that can call itself starts.
pub(crate) const STACK_LIMIT: u32 = PAGE + 0x3C;

/// How much of VBlank may be used for transfers, in bytes of DMA, and what starting one costs in the same measure. A
/// VBlank has 37 lines of 165 bytes, and the handler needs the time of 250 before the first transfer starts.
const BUDGET: u32 = 5_600;
const START: u32 = 80;

/// What the kernel calls, and with what.
pub(crate) struct Calls {
    /// The functions to call before the game starts, in order.
    pub boot: Vec<u32>,
    pub step: u32,
    /// How many of the pads and the number of refreshes since the last step `step` wants.
    pub step_args: usize,
    pub show: u32,
    /// Gives the address of the saves, or 0 when the game has none.
    pub saves: Option<u32>,
    pub stack_limit: u16,
}

/// The pieces of code that the CPU's vectors point to, in the first bank.
pub(crate) struct Vectors {
    pub reset: u16,
    pub nmi: u16,
    pub brk: u16,
    pub nothing: u16,
}

impl Vectors {
    /// Places jumps that lead nowhere until `link`.
    pub fn place(rom: &mut Rom) -> Result<Vectors> {
        let mut code = Code::default();
        let labels: Vec<Label> = (0..4).map(|_| code.label()).collect();
        for (i, label) in labels.iter().enumerate() {
            code.here(*label);
            match i {
                0 => code.asm("sei\nclc\nxce\njml $000000"),
                1 | 2 => code.asm("jml $000000"),
                _ => code.op("rti"),
            }
        }
        let (_, labels) = rom.place(&code)?;
        let near = |i: usize| labels[i] as u16;
        Ok(Vectors {
            reset: near(0),
            nmi: near(1),
            brk: near(2),
            nothing: near(3),
        })
    }

    pub fn link(&self, rom: &mut Rom, [reset, nmi, brk]: [u32; 3]) {
        let at = [
            u32::from(self.reset) + 4,
            u32::from(self.nmi) + 1,
            u32::from(self.brk) + 1,
        ];
        for (at, to) in at.into_iter().zip([reset, nmi, brk]) {
            rom.patch(0x80_0000 + at, &to.to_le_bytes()[..3]);
        }
    }
}

const NMI: &str = "
    rep #$30
    pha
    phx
    phy
    phd
    phb
    lda #$1F00
    tcd
    pea #$8080
    plb
    plb
    lda $4210
    inc $00
    lda $02
    beq pads
    ldy #$0002
    sep #$20
    lda [$08],y
    sta $210D
    iny
    lda [$08],y
    sta $210D
    iny
    lda [$08],y
    sta $210E
    iny
    lda [$08],y
    sta $210E
    iny
    lda [$08],y
    sta $2111
    iny
    lda [$08],y
    sta $2111
    iny
    lda [$08],y
    sta $2112
    iny
    lda [$08],y
    sta $2112
    rep #$20
    lda #{BUDGET}
    sta $0E
next:
    ldy $0C
    cpy $12
    bcs sent
    lda [$08],y
    clc
    adc #$2000
    sta $14
    iny
    iny
    lda [$08],y
    adc #$007E
    sta $16
    iny
    iny
    lda [$08],y
    sta $18
    iny
    iny
    lda [$08],y
    sta $1A
    beq whole
    lda #$0000      ; DMA does not go on in the next bank
    sec
    sbc $14
    beq all
    cmp $1A
    bcc part
all:
    lda $1A
part:
    sta $1C
    lda $0E
    sec
    sbc #{START}
    bcc pads
    sta $0E
    cmp $1C
    bcs fits
    bit $18
    bmi pads        ; colours and sprites go as one
    and #$FFE0
    beq pads
    sta $1C
fits:
    lda $0E
    sec
    sbc $1C
    sta $0E
    lda $14
    sta $4302
    lda $1C
    sta $4305
    lda $18
    bmi special
    sta $2116
    lda #$1801
    bra go
special:
    asl
    bmi sprites
    lsr
    sep #$20
    sta $2121
    rep #$20
    lda #$2200
    bra go
sprites:
    lda $18
    and #$01FF
    sta $2102
    lda #$0400
go:
    sta $4300
    sep #$20
    lda $16
    sta $4304
    lda #$01
    sta $420B
    rep #$20
    lda $1A
    cmp $1C
    bne more
whole:
    lda $0C
    clc
    adc #$0008
    sta $0C
    bra next
more:
    ldy $0C
    lda [$08],y
    clc
    adc $1C
    sta [$08],y
    iny
    iny
    lda [$08],y
    adc #$0000
    sta [$08],y
    iny
    iny
    lda $1C
    lsr
    clc
    adc [$08],y
    sta [$08],y
    iny
    iny
    lda [$08],y
    sec
    sbc $1C
    sta [$08],y
    bra next
sent:
    stz $02
pads:
    ldx #$0400
busy:
    lda $4212
    and #$0001
    beq read
    dex
    bne busy
read:
    lda $4218
    sta $04
    lda $421A
    sta $06
    plb
    pld
    ply
    plx
    pla
    rti
";

/// Turns the screen to one colour, which tells why the game stopped, and stops the CPU for good.
const STOP: &str = "
    sei
    rep #$30
    lda #$0000
    tcd
    pea #$8080
    plb
    plb
    sep #$20
    lda #$80
    sta $2100
    stz $4200
    stz $212C
    stz $2121
    rep #$20
    lda $02,s       ; the address after BRK and its number
    dec
    sta $1F32
    sta $10
    lda $04,s
    and #$00FF
    sta $1F34
    sta $12
    lda [$10]
    and #$00FF
    sta $1F30
    asl
    tax
    lda colours,x
    sep #$20
    sta $2122
    xba
    sta $2122
    lda #$0F
    sta $2100
    stp
colours:
.byte 31,0, 31,0, 31,124, 31,2, 255,3, 0,124
";

const START_UP: &str = "
    rep #$38
    lda #$0000
    tcd
    lda #{STACK_TOP}
    tcs
    pea #$8080
    plb
    plb
    sep #$20
    lda #$01
    sta $420D
    lda #$8F
    sta $2100
    stz $4200
    stz $420B
    stz $420C
    ldx #$0032
registers:
    stz $2101,x
    stz $2101,x
    dex
    bpl registers
    rep #$20
    lda #zeros      ; all of work RAM becomes zero
    sta $4302
    lda #$8008
    sta $4300
    stz $4305
    stz $2181
    sep #$20
    lda #$80
    sta $4304
    stz $2183
    lda #$01
    sta $420B
    sta $420B
    rep #$20
";

const SOUND_START: &str = "
    sep #$20
    ldy #$8000
greeting:
    lda #$AA
    cmp $2140
    bne again
    lda #$BB
    cmp $2141
    beq answer
again:
    dey
    bne greeting
    jmp silent
answer:
    rep #$20
    lda #{ARAM}
    sta $2142
    sep #$20
    lda #$01
    sta $2141
    lda #$CC
    sta $2140
first:
    cmp $2140
    bne first
    ldx #$0000
send:
    lda driver,x
    sta $2141
    txa
    sta $2140
taken:
    cmp $2140
    bne taken
    inx
    cpx #{LENGTH}
    bcc send
    rep #$20
    lda #{ARAM}
    sta $2142
    sep #$20
    stz $2141
    lda #{KICK}
    sta $2140
    ldy #$8000
runs:
    lda $2140
    beq ready
    dey
    bne runs
ready:
    stz $2140
silent:
    rep #$20
";

/// Copies the parts of the program's memory that are not zero. DMA writes them through one register.
const SEGMENTS: &str = "
    ldx #$0000
segment:
    cpx #{SEGMENTS}
    bcs loaded
    lda source,x
    sta $4302
    lda bank,x
    sta $10
    lda target,x
    sta $2181
    lda half,x
    sta $12
    lda length,x
    sta $4305
    lda #$8000
    sta $4300
    sep #$20
    lda $10
    sta $4304
    lda $12
    sta $2183
    lda #$01
    sta $420B
    rep #$20
    txa
    clc
    adc #$000A
    tax
    bra segment
loaded:
";

const SCREEN: &str = "
    sep #$20
    lda #$02
    sta $2101
    lda #$09
    sta $2105
    lda #$30
    sta $2107
    lda #$38
    sta $2109
    stz $210B
    lda #$02
    sta $210C
    lda #$80
    sta $2115
    lda #$15
    sta $212C
    rep #$20
";

/// Sends the sound commands of the block and waits for each until the sound CPU has it.
const SOUNDS: &str = "
    ldy #$000A
    lda [$08],y
    beq quiet
    sta $22
    ldy #$000C
command:
    iny
    lda [$08],y
    sep #$20
    sta $2141
    iny
    lda [$08],y
    sta $2142
    iny
    lda [$08],y
    sta $2143
    dey
    dey
    dey
    lda [$08],y
    sta $2140
    ldx #$0200
hears:
    cmp $2140
    beq heard
    dex
    bne hears
heard:
    rep #$20
    iny
    iny
    iny
    iny
    dec $22
    bne command
quiet:
";

/// Copies the saves between the cartridge and the program's memory, whose address is at $24, 16 bits at a time.
fn saves(from: &str, to: &str) -> String {
    format!(
        "
    ldy #{:}
copy:
    dey
    dey
    lda [{from}],y
    sta [{to}],y
    cpy #$0000
    bne copy
",
        hex(BATTERY_BYTES)
    )
}
