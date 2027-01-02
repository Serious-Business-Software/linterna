//! The machine code that programs share: what the CPU has no instruction for. Everything here is called with `JSL`, has
//! its operands in the direct page (`a` at `$00`, `b` at `$08`), and may change all registers and `$00` to `$1F`.

use crate::asm::Code;
use crate::rom::Rom;
use crate::wasm_ir::Trap;
use anyhow::Result;

/// Where the routines are.
#[derive(Clone, Debug, Default)]
pub(crate) struct Runtime {
    /// 16 by 16 bits, the low 16 in the accumulator.
    pub multiply_low: u32,
    /// 16 by 16 bits to 32.
    pub multiply_16: u32,
    /// 32 by 32 bits to 32.
    pub multiply_32: u32,
    /// 32 by 32 bits with signs to 64.
    pub multiply_signed: u32,
    pub multiply_64: u32,
    /// The quotient goes to `a` and the remainder to `b`.
    pub divide_16: u32,
    pub divide_32: u32,
    pub divide_signed_32: u32,
    pub divide_64: u32,
    pub divide_signed_64: u32,
    pub shift_left_32: u32,
    pub shift_left_64: u32,
    pub shift_right_32: u32,
    pub shift_right_64: u32,
    pub shift_signed_32: u32,
    pub shift_signed_64: u32,
    pub rotate_left_32: u32,
    pub rotate_left_64: u32,
    pub rotate_right_32: u32,
    pub rotate_right_64: u32,
    /// Count the bits of `a`, with how many there can be in X.
    pub clz: u32,
    pub ctz: u32,
    pub popcnt: u32,
    /// `$08` bytes from `$04` to `$00`, which may overlap.
    pub copy: u32,
    /// `$08` bytes of `$04` from `$00` on.
    pub fill: u32,
    /// Calls entry `$08` of the table, which has to be of the type in X.
    pub call_indirect: u32,
}

/// `BRK` with the number of a trap, at the label `trap`.
fn stop(why: Trap) -> String {
    format!("trap:\n.byte 0, {}\n", why as u8)
}

/// Multiplies the 16-bit words at `$00` and `$08` with the CPU's multiplier for bytes, which needs 8 cycles. The
/// result is at `$18`, and its upper word in the accumulator. Needs bank `$80` as the data bank.
const PRODUCT: &str = "
product:
    sep #$20
    lda $00
    sta $4202
    lda $08
    sta $4203
    lda $09
    nop
    nop
    ldx $4216
    sta $4203
    stz $11
    stx $16
    nop
    ldx $4216
    lda $01
    sta $4202
    lda $08
    sta $4203
    stx $12
    nop
    lda $09
    ldy $4216
    sta $4203
    rep #$20
    tya
    clc
    adc $12
    sta $12
    lda #$0000
    rol
    sta $14
    lda $16
    clc
    adc $11
    sta $18
    lda $4216
    adc $13
    sta $1A
    rts
";

fn divide_16() -> String {
    let trap = stop(Trap::Divide);
    format!(
        "
    lda $08
    beq trap
    cmp #$0100
    bcs long
    lda $00
    sta $004204
    sep #$20
    lda $08
    sta $004206
    rep #$20
    nop
    nop
    nop
    nop
    nop
    lda $004214
    sta $00
    lda $004216
    sta $08
    rtl
long:
    lda #$0000
    ldx #$0010
next:
    asl $00
    rol
    bcs fits
    cmp $08
    bcc less
fits:
    sbc $08
    inc $00
less:
    dex
    bne next
    sta $08
    rtl
{trap}"
    )
}

/// Divides `words` words bit by bit, after skipping the words of the dividend that are zero.
fn divide(words: u32) -> String {
    let last = 2 * (words - 1);
    let each = |line: &dyn Fn(u32) -> String| (0..words).map(line).collect::<String>();
    let clear = each(&|i| format!("stz ${:02X}\n", 0x10 + 2 * i));
    let any = each(&|i| format!("ora ${:02X}\n", 8 + 2 * i));
    let mut skip = String::new();
    // While the top word is zero, the words move up by one.
    for i in (1..words).rev() {
        skip += &format!("lda ${:02X}\nsta ${:02X}\n", 2 * i - 2, 2 * i);
    }
    let shift = each(&|i| format!("rol ${:02X}\n", 2 * i)).replacen("rol", "asl", 1);
    let shift_rest = each(&|i| format!("rol ${:02X}\n", 0x10 + 2 * i));
    let subtract = each(&|i| {
        let (r, b) = (0x10 + 2 * i, 8 + 2 * i);
        format!(
            "lda ${r:02X}\nsbc ${b:02X}\n{}",
            if i < words - 1 { "pha\n" } else { "" }
        )
    });
    let drop = "pla\n".repeat(words as usize - 1);
    let keep: String = (0..words - 1)
        .rev()
        .map(|i| format!("pla\nsta ${:02X}\n", 0x10 + 2 * i))
        .collect();
    let finish = each(&|i| format!("lda ${:02X}\nsta ${:02X}\n", 0x10 + 2 * i, 8 + 2 * i));
    let trap = stop(Trap::Divide);
    format!(
        "
    lda #$0000
    {any}
    beq trap
    {clear}
    ldx #${:04X}
skip:
    lda ${last:02X}
    bne next
    {skip}
    stz $00
    txa
    sec
    sbc #$0010
    tax
    bne skip
    bra done
next:
    {shift}
    {shift_rest}
    bcs over
    sec
    {subtract}
    bcs fits
    {drop}
    dex
    bne next
    bra done
over:
    {subtract}
fits:
    sta ${:02X}
    {keep}
    inc $00
    dex
    bne next
done:
    {finish}
    rtl
{trap}",
        16 * words,
        0x10 + last,
    )
}

/// Divides numbers with signs: without them first, and then the quotient and the remainder get theirs. X is not 0 when
/// the quotient is wanted, which can be too large.
fn divide_signed(words: u32, unsigned: u32) -> String {
    let last = 2 * (words - 1);
    let negate = |at: u32| {
        let each = (0..words).map(|i| {
            let at = at + 2 * i;
            format!("lda #$0000\nsbc ${at:02X}\nsta ${at:02X}\n")
        });
        format!("sec\n{}", each.collect::<String>())
    };
    let trap = stop(Trap::Divide);
    format!(
        "
    phx
    lda ${last:02X}
    pha
    eor ${b:02X}
    pha
    lda ${last:02X}
    bpl first
    {na}
first:
    lda ${b:02X}
    bpl second
    {nb}
second:
    jsl ${unsigned:06X}
    pla
    bpl same
    {na}
    bra rest
same:
    lda ${last:02X}
    bpl rest
    lda $03,s
    bne trap
rest:
    pla
    bpl end
    {nb}
end:
    plx
    rtl
{trap}",
        b = 8 + last,
        na = negate(0),
        nb = negate(8),
    )
}

/// Shifts or rotates `words` words by the count at `$08`: whole words first, then bits.
fn shift(words: u32, left: bool, fill: &str) -> String {
    let last = 2 * (words - 1);
    let order: Vec<u32> = if left {
        (0..words).rev().collect()
    } else {
        (0..words).collect()
    };
    let fill = match fill {
        "zero" => "stz $10".to_string(),
        "sign" => format!("lda ${last:02X}\nasl\nlda #$0000\nsbc #$0000\neor #$FFFF\nsta $10"),
        _ => format!("lda ${:02X}\nsta $10", if left { last } else { 0 }),
    };
    let mut whole = String::new();
    for pair in order.windows(2) {
        whole += &format!("lda ${:02X}\nsta ${:02X}\n", 2 * pair[1], 2 * pair[0]);
    }
    let end = 2 * order[order.len() - 1];
    // The bits that come in are at the end of $10 that is next to the value.
    let (take, step) = if left {
        ("asl $10", "rol")
    } else {
        ("lsr $10", "ror")
    };
    let bits: String = order
        .iter()
        .rev()
        .map(|i| format!("{step} ${:02X}\n", 2 * i))
        .collect();
    format!(
        "
    lda $08
    and #${mask:04X}
    sta $08
words:
    cmp #$0010
    bcc bits
    sbc #$0010
    sta $08
    {fill}
    {whole}
    lda $10
    sta ${end:02X}
    lda $08
    bra words
bits:
    tax
    beq end
    {fill}
next:
    {take}
    {bits}
    dex
    bne next
end:
    rtl
",
        mask = 16 * words - 1,
    )
}

const COUNT_LEADING: &str = "
    stx $10
    ldy #$0000
    cpx #$0040
    beq words
    lda $02
    sta $06
    lda $00
    sta $04
words:
    lda $06
    bne bits
    tya
    clc
    adc #$0010
    tay
    cpy $10
    bcs all
    lda $04
    sta $06
    lda $02
    sta $04
    lda $00
    sta $02
    bra words
bits:
    bmi all
next:
    iny
    asl
    bpl next
all:
    tya
    rtl
";

const COUNT_TRAILING: &str = "
    stx $10
    ldy #$0000
words:
    lda $00
    bne bits
    tya
    clc
    adc #$0010
    tay
    cpy $10
    bcs all
    lda $02
    sta $00
    lda $04
    sta $02
    lda $06
    sta $04
    bra words
bits:
    lsr
    bcs all
    iny
    bra bits
all:
    tya
    rtl
";

const COUNT_ONES: &str = "
    ldy #$0000
    ldx #$0006
words:
    lda $00,x
    beq none
next:
    asl
    bcc zero
    iny
zero:
    cmp #$0000
    bne next
none:
    dex
    dex
    bpl words
    tya
    rtl
";

/// Copies and fills work on words with two pointers, and on a last byte. `LDA [$00],Y` goes on in the next bank.
const MEMORY: &str = "
    lda $08
    ora $0A
    beq end
    lda $00         ; the pointers, for the start of the memory at $7E:2000
    clc
    adc #$2000
    sta $10
    lda $02
    adc #$007E
    sta $12
";

fn copy() -> String {
    let trap = stop(Trap::Unreachable);
    format!(
        "{MEMORY}
    lda $04
    clc
    adc #$2000
    sta $14
    lda $06
    adc #$007E
    sta $16
    lda $0A
    bne trap
    lda $14         ; does the destination start inside the source?
    cmp $10
    lda $16
    sbc $12
    bcs up
    lda $14
    clc
    adc $08
    tax
    lda $16
    adc #$0000
    cpx $10
    sbc $12
    bcc up
    lda $08         ; from the end
    tay
    lsr
    bcc even
    dey
    sep #$20
    lda [$14],y
    sta [$10],y
    rep #$20
    cpy #$0000
    beq end
even:
    dey
    dey
    lda [$14],y
    sta [$10],y
    cpy #$0000
    bne even
end:
    rtl
up:
    lda $12         ; MVN is fast, but it stays in its banks
    cmp $16
    bne slow
    lda $08
    dec
    clc
    adc $14
    bcs slow
    lda $08
    dec
    clc
    adc $10
    bcs slow
    ldx $14
    ldy $10
    lda $16
    cmp #$007E
    beq first
    lda $08
    dec
    mvn $7F,$7F
    bra back
first:
    lda $08
    dec
    mvn $7E,$7E
back:
    pea #$7E7E
    plb
    plb
    rtl
slow:
    ldy #$0000
    lda $08
    lsr
    beq last
    tax
next:
    lda [$14],y
    sta [$10],y
    iny
    iny
    dex
    bne next
last:
    lda $08
    lsr
    bcc done
    sep #$20
    lda [$14],y
    sta [$10],y
    rep #$20
done:
    rtl
{trap}"
    )
}

fn fill() -> String {
    let trap = stop(Trap::Unreachable);
    format!(
        "{MEMORY}
    lda $0A
    bne trap
    sep #$20
    lda $04
    sta $05
    rep #$20
    ldy #$0000
    lda $08
    lsr
    beq last
    tax
    lda $04
next:
    sta [$10],y
    iny
    iny
    dex
    bne next
last:
    lda $08
    lsr
    bcc end
    sep #$20
    lda $04
    sta [$10],y
    rep #$20
end:
    rtl
{trap}"
    )
}

/// The table has 8 bytes for each entry: the address of the code, a byte of nothing, and the type plus one, which is 0
/// for an entry without a function.
fn call_indirect(table: u32, entries: usize) -> String {
    let trap = stop(Trap::Table);
    format!(
        "
    lda $0A
    bne trap
    lda $08
    cmp #${entries:04X}
    bcs trap
    asl
    asl
    asl
    stx $0A
    tax
    lda ${types:06X},x
    dec
    cmp $0A
    bne trap
    lda ${table:06X},x
    sta $0C
    lda ${banks:06X},x
    sta $0E
    jml [$000C]
{trap}",
        types = table + 4,
        banks = table + 2,
    )
}

/// Runs `inner` with bank `$80` as the data bank, where the multiplier is.
fn in_bank_80(inner: &str) -> String {
    format!("phb\nphk\nplb\n{inner}\nplb\nrtl\n{PRODUCT}")
}

const MULTIPLY_LOW: &str = "
    phb
    phk
    plb
    sep #$20
    lda $00
    sta $4202
    lda $08
    sta $4203
    lda $09
    nop
    nop
    ldx $4216
    sta $4203
    stx $10
    nop
    nop
    ldx $4216
    lda $01
    sta $4202
    lda $08
    sta $4203
    txa
    clc
    adc $11
    clc
    adc $4216
    sta $11
    rep #$20
    plb
    lda $10
    rtl
";

/// The signs of `a` and `b` count 2^32 too much of the other number each.
const MULTIPLY_SIGNED: &str = "
    jsr wide
    lda $1E
    bpl first
    lda $04
    sec
    sbc $0C
    sta $04
    lda $06
    sbc $0E
    sta $06
first:
    lda $0E
    bpl second
    lda $04
    sec
    sbc $1C
    sta $04
    lda $06
    sbc $1E
    sta $06
second:
";

/// Multiplies the 32-bit numbers at `$00` and `$08` to 64 bits at `$00`, and leaves them at `$1C` and `$0C`.
const WIDE: &str = "
wide:
    lda $00
    sta $1C
    lda $02
    sta $1E
    lda $08
    sta $0C
    lda $0A
    sta $0E
    jsr product     ; the low words
    lda $18
    pha
    lda $1A
    pha
    lda $1E
    sta $00
    jsr product     ; the upper word of a
    pla
    clc
    adc $18
    sta $02
    lda $1A
    adc #$0000
    sta $04
    lda $0E
    sta $08
    jsr product     ; the upper words
    lda $04
    clc
    adc $18
    sta $04
    lda $1A
    adc #$0000
    sta $06
    lda $1C
    sta $00
    jsr product     ; the upper word of b
    lda $02
    clc
    adc $18
    sta $02
    lda $04
    adc $1A
    sta $04
    bcc small
    inc $06
small:
    pla
    sta $00
    rts
";

/// The low 32 bits.
const MULTIPLY_32: &str = "
    jsr product
    lda $18
    pha
    lda $1A
    pha
    lda $0A
    beq first
    ldx $08
    stx $0E
    sta $08
    jsr product
    pla
    clc
    adc $18
    pha
    lda $0E
    sta $08
first:
    lda $02
    beq second
    sta $00
    jsr product
    pla
    clc
    adc $18
    pha
second:
    pla
    sta $02
    pla
    sta $00
";

/// The low 64 bits, as the 128-bit product of 32-bit halves without what is above them.
const MULTIPLY_64: &str = "
    lda $04
    ora $06
    pha
    lda $0C
    ora $0E
    pha
    ldx #$000E
save:
    lda $00,x
    pha
    dex
    dex
    bpl save
    jsr wide
    lda $00         ; $00..$07 is the product of the lower halves
    sta $1E40
    lda $02
    sta $1E42
    lda $04
    sta $1E44
    lda $06
    sta $1E46
    ldx #$0000
load:
    pla
    sta $1E50,x
    inx
    inx
    cpx #$0010
    bcc load
    pla
    beq first
    lda $1E50       ; the lower half of a and the upper of b
    sta $00
    lda $1E52
    sta $02
    lda $1E5C
    sta $08
    lda $1E5E
    sta $0A
    jsr wide
    lda $00
    clc
    adc $1E44
    sta $1E44
    lda $02
    adc $1E46
    sta $1E46
first:
    pla
    beq second
    lda $1E54
    sta $00
    lda $1E56
    sta $02
    lda $1E58
    sta $08
    lda $1E5A
    sta $0A
    jsr wide
    lda $00
    clc
    adc $1E44
    sta $1E44
    lda $02
    adc $1E46
    sta $1E46
second:
    ldx #$0006
give:
    lda $1E40,x
    sta $00,x
    dex
    dex
    bpl give
";

impl Runtime {
    /// Puts the runtime into `rom`. `table` is the address of the table for indirect calls.
    pub fn place(rom: &mut Rom, table: u32, entries: usize) -> Result<Runtime> {
        let mut put = |source: &str| -> Result<u32> {
            let mut code = Code::default();
            code.asm(source);
            Ok(rom.place(&code)?.0)
        };
        let divide_32 = put(&divide(2))?;
        let divide_64 = put(&divide(4))?;
        let low = "jsr product\nlda $18\nsta $00\nlda $1A\nsta $02";
        Ok(Runtime {
            multiply_low: put(MULTIPLY_LOW)?,
            multiply_16: put(&in_bank_80(low))?,
            multiply_32: put(&in_bank_80(MULTIPLY_32))?,
            multiply_signed: put(&(in_bank_80(MULTIPLY_SIGNED) + WIDE))?,
            multiply_64: put(&(in_bank_80(MULTIPLY_64) + WIDE))?,
            divide_16: put(&divide_16())?,
            divide_32,
            divide_signed_32: put(&divide_signed(2, divide_32))?,
            divide_64,
            divide_signed_64: put(&divide_signed(4, divide_64))?,
            shift_left_32: put(&shift(2, true, "zero"))?,
            shift_left_64: put(&shift(4, true, "zero"))?,
            shift_right_32: put(&shift(2, false, "zero"))?,
            shift_right_64: put(&shift(4, false, "zero"))?,
            shift_signed_32: put(&shift(2, false, "sign"))?,
            shift_signed_64: put(&shift(4, false, "sign"))?,
            rotate_left_32: put(&shift(2, true, "around"))?,
            rotate_left_64: put(&shift(4, true, "around"))?,
            rotate_right_32: put(&shift(2, false, "around"))?,
            rotate_right_64: put(&shift(4, false, "around"))?,
            clz: put(COUNT_LEADING)?,
            ctz: put(COUNT_TRAILING)?,
            popcnt: put(COUNT_ONES)?,
            copy: put(&copy())?,
            fill: put(&fill())?,
            call_indirect: put(&call_indirect(table, entries))?,
        })
    }
}
