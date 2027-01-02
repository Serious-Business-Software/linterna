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
opt-level = 2
lto = "fat"
codegen-units = 1
panic = "abort"

[workspace]
"#;

const SHIM_LIB: &str = r#"//! Generated `#![no_std]` Super NES Wasm entry points for `{PACKAGE}`.
#![no_std]

extern crate alloc;

use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;
use core::marker::PhantomData;
use snes::game::save::SaveGame;
use snes::game::Game;
use snes::Runner;

/// The end of the memory that the cartridge gives the game.
const MEMORY_END: usize = {MEMORY_END};

extern "C" {
    static __heap_base: u8;
}

/// A free part of the heap. They are in a list, in the order of their addresses, and never touch.
#[repr(C)]
struct Free {
    next: *mut Free,
    size: usize,
}

struct Heap(UnsafeCell<Free>);

// The game runs on one thread, and no interrupt calls it.
unsafe impl Sync for Heap {}

#[global_allocator]
static HEAP: Heap = Heap(UnsafeCell::new(Free { next: core::ptr::null_mut(), size: 0 }));

impl Heap {
    unsafe fn start(&self) {
        let at = (core::ptr::addr_of!(__heap_base) as usize + 7) & !7;
        let first = at as *mut Free;
        first.write(Free { next: core::ptr::null_mut(), size: MEMORY_END - at });
        (*self.0.get()).next = first;
    }
}

fn rounded(layout: Layout) -> usize {
    (layout.size().max(8) + 7) & !7
}

unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let size = rounded(layout);
        if layout.align() > 8 {
            return core::ptr::null_mut();
        }
        let mut before = self.0.get();
        let mut at = (*before).next;
        while !at.is_null() {
            let Free { next, size: free } = at.read();
            if free >= size {
                (*before).next = if free == size {
                    next
                } else {
                    let rest = at.cast::<u8>().add(size).cast::<Free>();
                    rest.write(Free { next, size: free - size });
                    rest
                };
                return at.cast();
            }
            before = at;
            at = next;
        }
        core::ptr::null_mut()
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let mut size = rounded(layout);
        let block = ptr.cast::<Free>();
        let mut before = self.0.get();
        let mut next = (*before).next;
        while !next.is_null() && next < block {
            before = next;
            next = (*before).next;
        }
        if !next.is_null() && ptr.add(size) == next.cast() {
            size += (*next).size;
            next = (*next).next;
        }
        if before != self.0.get() && before.cast::<u8>().add((*before).size) == ptr {
            (*before).size += size;
            (*before).next = next;
        } else {
            block.write(Free { next, size });
            (*before).next = block;
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    core::arch::wasm32::unreachable()
}

type GameType = {CRATE}::{GAME_TYPE};

/// Turns saves on for a game that has them. Of the two `start`s below, the compiler takes the one for `SaveGame` when
/// the game implements it, because it finds that one first.
struct Start<G>(PhantomData<G>);

trait Saving<G: Game> {
    fn start(&self, runner: Runner<G>) -> (Runner<G>, bool);
}

impl<G: SaveGame + 'static> Saving<G> for Start<G> {
    fn start(&self, runner: Runner<G>) -> (Runner<G>, bool) {
        (runner.with_saves(), true)
    }
}

trait Plain<G: Game> {
    fn start(&self, runner: Runner<G>) -> (Runner<G>, bool);
}

impl<G: Game> Plain<G> for &Start<G> {
    fn start(&self, runner: Runner<G>) -> (Runner<G>, bool) {
        (runner, false)
    }
}

struct Holder(UnsafeCell<Option<(Runner<GameType>, bool)>>);
unsafe impl Sync for Holder {}

static RUNNER: Holder = Holder(UnsafeCell::new(None));

fn running() -> &'static mut (Runner<GameType>, bool) {
    match unsafe { (*RUNNER.0.get()).as_mut() } {
        Some(running) => running,
        None => core::arch::wasm32::unreachable(),
    }
}

#[no_mangle]
pub extern "C" fn snes_boot() {
    unsafe { HEAP.start() };
    let config = <GameType as Game>::Config::default();
    let Ok(runner) = Runner::<GameType>::new(config, 1) else {
        core::arch::wasm32::unreachable()
    };
    #[allow(unused_imports)]
    let started = (&Start::<GameType>(PhantomData)).start(runner{SOUNDS});
    unsafe { *RUNNER.0.get() = Some(started) };
}

#[no_mangle]
pub extern "C" fn snes_step(pad1: u32, pad2: u32, refreshes: u32) -> u32 {
    running().0.step_vblank(pad1, pad2, refreshes)
}

#[no_mangle]
pub extern "C" fn snes_ppu_ptr() -> u32 {
    running().0.show_block_ptr() as u32
}

/// Where the saves are, or 0 when the game has none.
#[no_mangle]
pub extern "C" fn snes_save_ptr() -> u32 {
    let (runner, saves) = running();
    if *saves {
        runner.sram().as_bytes().as_ptr() as u32
    } else {
        0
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

    let sounds = settings.sounds.as_ref().map_or(String::new(), |path| {
        format!(".with_sounds({crate_ident}::{path}())")
    });
    let lib_rs = SHIM_LIB
        .replace("{PACKAGE}", &game.package)
        .replace("{CRATE}", &crate_ident)
        .replace("{GAME_TYPE}", &settings.game_type)
        .replace("{MEMORY_END}", &settings.memory.to_string())
        .replace("{SOUNDS}", &sounds);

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
        .env("RUSTFLAGS", "--cfg linterna_no_default_font")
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
            "target-feature=+bulk-memory",
            "-C",
            "link-arg=-zstack-size=32768",
            "-C",
            "link-arg=--stack-first",
            "-C",
            "link-arg=--export=__heap_base",
            "-C",
            "link-arg=--initial-memory=131072",
            // For the compiler, which makes the stack and the data as small as they can be.
            "-C",
            "link-arg=--emit-relocs",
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
