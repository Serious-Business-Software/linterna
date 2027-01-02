//! Native 16-bit WDC 65C816 Ahead-Of-Time (AOT) compiler and LoROM `.sfc` cartridge linker.

use crate::asm::Target;
use crate::codegen::{self, MEMORY, Program};
use crate::facts::Facts;
use crate::frames::{Frames, STACK_TOP};
use crate::kernel::{self, Calls, Vectors};
use crate::layout;
use crate::rom::Rom;
use crate::runtime::Runtime;
use crate::settings::Region;
use crate::stacks::{Stacks, called};
use crate::wasm_ir::WasmModule;
use crate::webs;
use anyhow::{Result, ensure};

/// Where the program's memory starts, after the 8 KiB that the kernel and the functions' variables have.
pub const WASM_LINEAR_BASE: u32 = MEMORY;
/// The rest of the 128 KiB of work RAM. A game that needs at most 64 KiB is much faster, since 16 bits are an address.
pub const WASM_MAX_LINEAR_BYTES: u32 = 0x1_E000;

/// Parsed 64-byte Super NES Internal Cartridge Header at `$00:FFB0..$00:FFFF` (LoROM file offset `0x7FB0..0x7FFF`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoRomHeader {
    pub maker_code: [u8; 2],
    pub game_code: [u8; 4],
    pub title: [u8; 21],
    pub map_mode: u8,
    pub cartridge_type: u8,
    pub rom_size_code: u8,
    pub sram_size_code: u8,
    pub country_code: u8,
    pub developer_id: u8,
    pub mask_rom_version: u8,
    pub complement: u16,
    pub checksum: u16,
    pub native_nmi: u16,
    pub emulation_reset: u16,
}

impl LoRomHeader {
    /// Reads the 64-byte LoROM internal header from `rom[0x7FB0..0x8000]`.
    pub fn read(rom: &[u8]) -> Result<LoRomHeader> {
        ensure!(
            rom.len() >= 0x8000,
            "ROM is too small ({} bytes) to hold a LoROM header at 0x7FB0",
            rom.len()
        );
        let mut maker_code = [0u8; 2];
        maker_code.copy_from_slice(&rom[0x7FB0..0x7FB2]);
        let mut game_code = [0u8; 4];
        game_code.copy_from_slice(&rom[0x7FB2..0x7FB6]);
        let mut title = [0u8; 21];
        title.copy_from_slice(&rom[0x7FC0..0x7FD5]);
        Ok(LoRomHeader {
            maker_code,
            game_code,
            title,
            map_mode: rom[0x7FD5],
            cartridge_type: rom[0x7FD6],
            rom_size_code: rom[0x7FD7],
            sram_size_code: rom[0x7FD8],
            country_code: rom[0x7FD9],
            developer_id: rom[0x7FDA],
            mask_rom_version: rom[0x7FDB],
            complement: u16::from_le_bytes([rom[0x7FDC], rom[0x7FDD]]),
            checksum: u16::from_le_bytes([rom[0x7FDE], rom[0x7FDF]]),
            native_nmi: u16::from_le_bytes([rom[0x7FEA], rom[0x7FEB]]),
            emulation_reset: u16::from_le_bytes([rom[0x7FFC], rom[0x7FFD]]),
        })
    }
}

/// A cartridge, and what is known about it.
#[derive(Clone, Debug)]
pub struct Cartridge {
    pub rom: Vec<u8>,
    /// The address of each Wasm function, by its number.
    pub functions: Vec<u32>,
    /// How many bytes of the low work RAM the functions use at the deepest call.
    pub frame_bytes: u32,
    /// How many bytes of the game's memory its stack and data take.
    pub fixed_bytes: u32,
}

/// Compiles a WebAssembly module exporting `snes_boot`, `snes_step` and `snes_ppu_ptr() -> u32` into the `.sfc` image of
/// a cartridge. `snes_step` takes the two pads and the number of refreshes since its last call, or fewer of these. A
/// module with saves exports `snes_save_ptr() -> u32` too.
pub fn compile_wasm_to_snes_rom(
    wasm_bytes: &[u8],
    raw_title: &str,
    region: Region,
    mask_rom_version: u8,
) -> Result<Vec<u8>> {
    compile(wasm_bytes, raw_title, region, mask_rom_version, None).map(|cartridge| cartridge.rom)
}

/// How much memory the program has, when it is to have at most `limit`, and how much of it its stack and data take. One
/// with up to 64 KiB uses 16-bit addresses. A larger one has to keep below the [`WASM_MAX_LINEAR_BYTES`] of the console,
/// and says with `__heap_base` where its data ends.
fn memory_bytes(module: &WasmModule, limit: Option<u32>) -> Result<(u32, u32)> {
    let limit = limit
        .unwrap_or(WASM_MAX_LINEAR_BYTES)
        .min(WASM_MAX_LINEAR_BYTES);
    let pages = u64::from(module.initial_pages) * 65_536;
    let fixed = module
        .heap_base
        .map_or(pages, |base| pages.min(u64::from(base)));
    ensure!(
        fixed <= u64::from(limit),
        "the game needs {fixed} bytes of memory, and it has {limit}"
    );
    Ok((pages.min(u64::from(limit)) as u32, fixed as u32))
}

/// Like [`compile_wasm_to_snes_rom`], for a game that is to have `memory` bytes, and with what tests and measurements
/// want to know.
pub fn compile(
    wasm_bytes: &[u8],
    raw_title: &str,
    region: Region,
    mask_rom_version: u8,
    memory: Option<u32>,
) -> Result<Cartridge> {
    let mut module = layout::load(wasm_bytes)?;
    webs::split(&mut module);
    let module = module;
    let export = |name: &str| module.exports.get(name).copied();
    let needed = |name: &str| {
        export(name).ok_or_else(|| anyhow::anyhow!("Wasm module does not export `{name}`"))
    };
    let (boot, step, show) = (
        needed("snes_boot")?,
        needed("snes_step")?,
        needed("snes_ppu_ptr")?,
    );
    let (memory, fixed_bytes) = memory_bytes(&module, memory)?;
    for seg in &module.data {
        let end = u64::from(seg.offset) + seg.bytes.len() as u64;
        ensure!(
            end <= u64::from(memory),
            "the game's data at 0x{:X} ends at 0x{end:X}, outside its memory of {memory} bytes",
            seg.offset
        );
    }
    let facts = Facts::of(&module, memory <= 0x1_0000, module.stack_top());
    let mut frames = Frames::new(&module, &facts)?;
    let mut rom = Rom::default();
    let vectors = Vectors::place(&mut rom)?;
    let table = rom.place_data(&vec![0; 8 * module.table.len()])?;
    let runtime = Runtime::place(&mut rom, table, module.table.len())?;

    let stacks = Stacks::of(&module)?;
    stacks.check(module.stack_top())?;
    let program = Program {
        module: &module,
        facts: &facts,
        runtime: &runtime,
        stacks: &stacks,
    };
    let mut saved = 0;
    let mut functions = vec![0u32; module.funcs.len()];
    for (group, again) in &stacks.order {
        frames.place(&module, &facts, group, &called(&module, group));
        for f in group {
            let code = codegen::function(&program, &mut frames, *f);
            functions[*f as usize] = rom.place(&code)?.0;
            saved = saved.max(if *again { frames.own_bytes(*f) } else { 0 });
        }
        // The next group must not use the temporary values of any function of this one.
        let end = group.iter().map(|f| frames.funcs[*f as usize].end).max();
        for f in group {
            frames.funcs[*f as usize].end = end.unwrap_or(0);
        }
    }
    let frame_bytes = frames.end();
    let stack_limit = frame_bytes + stacks.cpu() + saved;
    ensure!(
        stack_limit <= STACK_TOP,
        "the game's functions need {stack_limit} bytes for their variables and calls at the deepest call, and the \
         console has {STACK_TOP} for them"
    );
    for (entry, f) in module.table.iter().enumerate() {
        let Some(f) = *f else { continue };
        let sig = &module.sigs[module.funcs[f as usize].sig_idx as usize];
        let kind = module.sigs.iter().position(|s| s == sig).unwrap_or(0) as u32 + 1;
        let thunk = rom.place(&codegen::thunk(&module, &frames, f))?.0;
        let at = table + 8 * entry as u32;
        rom.patch(at, &thunk.to_le_bytes());
        rom.patch(at + 4, &kind.to_le_bytes());
    }

    let mut segments = Vec::new();
    for seg in &module.data {
        for (i, part) in seg.bytes.chunks(0x4000).enumerate() {
            let to = seg.offset + 0x4000 * i as u32;
            segments.push((rom.place_data(part)?, to, part.len() as u16));
        }
    }
    let mut globals = Vec::new();
    for (global, (at, words)) in module.globals.iter().zip(&frames.globals) {
        let all = (0..*words as u32).map(|i| (at + 2 * i, (global.init >> (16 * i)) as u16));
        globals.extend(all.filter(|(_, value)| *value != 0));
    }
    let calls = Calls {
        boot: module.start_func.into_iter().chain([boot]).collect(),
        step,
        step_args: module.sigs[module.funcs[step as usize].sig_idx as usize]
            .params
            .len()
            .min(3),
        show,
        saves: export("snes_save_ptr"),
        stack_limit: stack_limit as u16,
    };
    let entries = kernel::place(&mut rom, &frames, &calls, &segments, &globals)?;
    vectors.link(&mut rom, entries);
    rom.link(|target| match target {
        Target::Addr(at) => at,
        Target::Func(f) => functions[f as usize],
    });
    let rom = with_header(&rom, &vectors, raw_title, region, mask_rom_version);
    Ok(Cartridge {
        rom,
        functions,
        frame_bytes,
        fixed_bytes,
    })
}

fn with_header(
    code: &Rom,
    vectors: &Vectors,
    raw_title: &str,
    region: Region,
    mask_rom_version: u8,
) -> Vec<u8> {
    let total_banks = code.banks.len().max(8).next_power_of_two();
    let rom_bytes_len = total_banks * 0x8000;
    let mut rom = vec![0u8; rom_bytes_len];
    for (i, bank) in code.banks.iter().enumerate() {
        let base = i * 0x8000;
        rom[base..base + bank.len()].copy_from_slice(bank);
    }

    let mut title = [b' '; 21];
    let mut game_code = *b"SNES";
    let mut code_i = 0;
    for (i, b) in raw_title.trim().bytes().take(21).enumerate() {
        let up = b.to_ascii_uppercase();
        title[i] = if (0x20..=0x7E).contains(&up) {
            up
        } else {
            b' '
        };
        if (up.is_ascii_uppercase() || up.is_ascii_digit()) && code_i < 4 {
            game_code[code_i] = up;
            code_i += 1;
        }
    }

    rom[0x7FB0..0x7FB2].copy_from_slice(b"LN");
    rom[0x7FB2..0x7FB6].copy_from_slice(&game_code);
    rom[0x7FB6..0x7FC0].fill(0x00);
    rom[0x7FC0..0x7FD5].copy_from_slice(&title);
    rom[0x7FD5] = 0x30; // FastROM LoROM ($30)
    rom[0x7FD6] = 0x02; // Cartridge Type: ROM + RAM + Battery ($02)
    let kb = (rom_bytes_len / 1024) as u32;
    rom[0x7FD7] = kb.trailing_zeros() as u8;
    rom[0x7FD8] = 0x03; // 8 KiB of battery-backed RAM at $70:0000
    rom[0x7FD9] = region.country_code();
    rom[0x7FDA] = 0x33;
    rom[0x7FDB] = mask_rom_version;

    // Pre-fill complement = 0xFFFF, checksum = 0x0000 (invariant 4-byte sum = 510)
    rom[0x7FDC] = 0xFF;
    rom[0x7FDD] = 0xFF;
    rom[0x7FDE] = 0x00;
    rom[0x7FDF] = 0x00;

    for at in (0x7FE4..0x8000)
        .step_by(2)
        .filter(|at| !(0x7FF0..0x7FF4).contains(at))
    {
        write_u16_at(&mut rom, at, vectors.nothing);
    }
    for (at, to) in [
        (0x7FE6, vectors.brk),
        (0x7FEA, vectors.nmi),
        (0x7FFC, vectors.reset),
    ] {
        write_u16_at(&mut rom, at, to);
    }

    let checksum = rom
        .iter()
        .map(|&b| u16::from(b))
        .fold(0u16, u16::wrapping_add);
    let complement = checksum ^ 0xFFFF;
    write_u16_at(&mut rom, 0x7FDC, complement);
    write_u16_at(&mut rom, 0x7FDE, checksum);
    rom
}

fn write_u16_at(buf: &mut [u8], pos: usize, val: u16) {
    buf[pos..pos + 2].copy_from_slice(&val.to_le_bytes());
}
