//! Stages and compiles the standalone `#![no_std]` WebAssembly shim crate for a Linterna game.

use crate::fit::{WASM_TARGET, cargo_metadata, slashes, snes_dependency_keys};
use crate::settings::Settings;
use anyhow::{Context, Result, ensure};
use builders::GameInfo;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const SHIM_MANIFEST: &str = r#"# Generated `#![no_std]` Super NES cartridge shim for {PACKAGE}.
[package]
name = "{CRATE}_snes_shim"
version = "0.0.0"
edition = "2021"
publish = false

[lib]
crate-type = ["cdylib"]

[dependencies]
{GAME_DEP}
snes = { {SNES_KEYS}, default-features = false }

[profile.release]
opt-level = "z"
lto = "fat"
codegen-units = 1
panic = "abort"

[workspace]
"#;

const SHIM_LIB: &str = r#"//! Generated `#![no_std]` Super NES Wasm C-ABI entry points for `{PACKAGE}`.
#![no_std]

extern crate alloc;

use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;

/// 176 KiB static arena mapped across SNES 128 KiB WRAM + LoROM Cartridge RAM (`$70..$7D`), supporting LIFO
/// reclamation and free-list reuse so per-frame `Vec` and `String` allocations run at 60 Hz with zero heap growth.
const ARENA_BYTES: usize = 180_224;
const MAX_FREE_BLOCKS: usize = 128;

struct ArenaState {
    buf: [u8; ARENA_BYTES],
    top: usize,
    free: [(usize, usize); MAX_FREE_BLOCKS],
    free_len: usize,
}

struct StaticArena(UnsafeCell<ArenaState>);

// Single-threaded bare-metal WDC 65C816 execution (`snes_step` runs strictly in the main thread outside NMI).
unsafe impl Sync for StaticArena {}

#[global_allocator]
static ALLOCATOR: StaticArena = StaticArena(UnsafeCell::new(ArenaState {
    buf: [0; ARENA_BYTES],
    top: 0,
    free: [(0, 0); MAX_FREE_BLOCKS],
    free_len: 0,
}));

unsafe impl GlobalAlloc for StaticArena {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let state = &mut *self.0.get();
        let align = layout.align().max(8);
        let size = (layout.size().max(1) + 7) & !7;
        let base_addr = state.buf.as_mut_ptr() as usize;

        // 1. Check free list for a matching block with proper alignment.
        let mut idx = 0;
        while idx < state.free_len {
            let (off, cap) = state.free[idx];
            let aligned_off = ((base_addr + off + align - 1) & !(align - 1)) - base_addr;
            let pad = aligned_off - off;
            if cap >= size + pad {
                let rem = cap - (size + pad);
                if pad == 0 && rem >= 16 {
                    state.free[idx] = (off + size, rem);
                } else {
                    state.free_len -= 1;
                    state.free[idx] = state.free[state.free_len];
                }
                return state.buf.as_mut_ptr().add(aligned_off);
            }
            idx += 1;
        }

        // 2. Bump from `top`.
        let curr = base_addr + state.top;
        let aligned = (curr + align - 1) & !(align - 1);
        let new_top = (aligned - base_addr) + size;
        if new_top > ARENA_BYTES {
            return core::ptr::null_mut();
        }
        state.top = new_top;
        state.buf.as_mut_ptr().add(aligned - base_addr)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let state = &mut *self.0.get();
        let base_addr = state.buf.as_ptr() as usize;
        let addr = ptr as usize;
        if addr < base_addr || addr >= base_addr + ARENA_BYTES {
            return;
        }
        let off = addr - base_addr;
        let size = (layout.size().max(1) + 7) & !7;

        // Fast LIFO reclamation when freeing the most recent allocation!
        if off + size == state.top {
            state.top = off;
            // Also collapse any adjacent free block right below `top`.
            let mut merged = true;
            while merged {
                merged = false;
                let mut i = 0;
                while i < state.free_len {
                    let (foff, fcap) = state.free[i];
                    if foff + fcap == state.top {
                        state.top = foff;
                        state.free_len -= 1;
                        state.free[i] = state.free[state.free_len];
                        merged = true;
                        break;
                    }
                    i += 1;
                }
            }
            return;
        }

        // Coalesce with an adjacent free block if possible.
        let mut i = 0;
        while i < state.free_len {
            let (foff, fcap) = state.free[i];
            if foff + fcap == off {
                state.free[i] = (foff, fcap + size);
                return;
            }
            if off + size == foff {
                state.free[i] = (off, fcap + size);
                return;
            }
            i += 1;
        }

        if state.free_len < MAX_FREE_BLOCKS {
            state.free[state.free_len] = (off, size);
            state.free_len += 1;
        } else {
            // Replace smallest free entry if this block is larger.
            let mut min_i = 0;
            let mut j = 1;
            while j < MAX_FREE_BLOCKS {
                if state.free[j].1 < state.free[min_i].1 {
                    min_i = j;
                }
                j += 1;
            }
            if size > state.free[min_i].1 {
                state.free[min_i] = (off, size);
            }
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    core::arch::wasm32::unreachable()
}

type GameType = {CRATE}::{GAME_TYPE};

struct Holder(UnsafeCell<Option<snes::Runner<GameType>>>);
unsafe impl Sync for Holder {}

static RUNNER: Holder = Holder(UnsafeCell::new(None));

#[no_mangle]
pub extern "C" fn snes_boot() {
    let config = <GameType as snes::game::Game>::Config::default();
    let runner = match snes::Runner::<GameType>::new(config, 1) {
        Ok(r) => r,
        Err(_) => core::arch::wasm32::unreachable(),
    };
    unsafe {
        *RUNNER.0.get() = Some(runner);
    }
}

#[no_mangle]
pub extern "C" fn snes_step(pad1: u32, pad2: u32) -> u32 {
    let slot = unsafe { &mut *RUNNER.0.get() };
    match slot.as_mut() {
        Some(runner) => runner.step_vblank(pad1, pad2),
        None => 0,
    }
}

#[no_mangle]
pub extern "C" fn snes_ppu_ptr() -> u32 {
    let slot = unsafe { &*RUNNER.0.get() };
    match slot.as_ref() {
        Some(runner) => runner.dma_block_ptr() as usize as u32,
        None => 0,
    }
}
"#;

/// Stages the standalone `#![no_std]` shim crate under `<game.root>/target/snes-stage/<package>/`, compiles it to
/// `wasm32-unknown-unknown`, and returns the raw `.wasm` module bytes.
pub fn compile_game_wasm(game: &GameInfo, settings: &Settings) -> Result<Vec<u8>> {
    let meta = cargo_metadata(game)?;
    let snes_keys = snes_dependency_keys(&meta, game)?;
    let stage_dir = game.root.join("target/snes-stage").join(&game.package);
    fs::create_dir_all(stage_dir.join("src"))
        .with_context(|| format!("creating {}", stage_dir.display()))?;

    let crate_ident = game.package.replace('-', "_");
    let feats = if settings.features.is_empty() {
        String::new()
    } else {
        let quoted: Vec<String> = settings.features.iter().map(|f| format!("{f:?}")).collect();
        format!(", features = [{}]", quoted.join(", "))
    };
    let game_dep = format!(
        "{} = {{ path = {:?}, default-features = false{feats} }}",
        game.package,
        slashes(&game.dir)
    );

    let manifest = SHIM_MANIFEST
        .replace("{PACKAGE}", &game.package)
        .replace("{CRATE}", &crate_ident)
        .replace("{GAME_DEP}", &game_dep)
        .replace("{SNES_KEYS}", &snes_keys);

    let lib_rs = SHIM_LIB
        .replace("{PACKAGE}", &game.package)
        .replace("{CRATE}", &crate_ident)
        .replace("{GAME_TYPE}", &settings.game_type);

    write_if_changed(&stage_dir.join("Cargo.toml"), manifest.as_bytes())?;
    write_if_changed(&stage_dir.join("src/lib.rs"), lib_rs.as_bytes())?;

    let root_lock = game.root.join("Cargo.lock");
    if root_lock.is_file() {
        let lock_bytes = fs::read(&root_lock)?;
        write_if_changed(&stage_dir.join("Cargo.lock"), &lock_bytes)?;
    }

    let shared_target: PathBuf = game.root.join("target/snes-wasm");
    let cargo_bin = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut cmd = Command::new(cargo_bin);
    cmd.current_dir(&stage_dir)
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .args([
            "rustc",
            "--offline",
            "--release",
            "--target",
            WASM_TARGET,
            "--target-dir",
        ])
        .arg(&shared_target)
        .args([
            "--",
            "-C",
            "target-cpu=mvp",
            "-C",
            "link-arg=-zstack-size=16384",
            "-C",
            "link-arg=--max-memory=524288",
        ]);

    let output = cmd
        .output()
        .context("could not start cargo rustc for SNES Wasm shim")?;
    ensure!(
        output.status.success(),
        "failed to compile {} to WebAssembly for SNES:\n{}",
        game.package,
        String::from_utf8_lossy(&output.stderr).trim()
    );

    let wasm_file = shared_target
        .join(WASM_TARGET)
        .join("release")
        .join(format!("{crate_ident}_snes_shim.wasm"));
    fs::read(&wasm_file)
        .with_context(|| format!("reading compiled Wasm shim {}", wasm_file.display()))
}

fn write_if_changed(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    if fs::read(path).ok().as_deref() != Some(bytes) {
        fs::write(path, bytes).with_context(|| format!("writing {}", path.display()))?;
    }
    Ok(())
}
