//! Stages a standalone `#![no_std]` Rust `cdylib` shim under `<game.root>/target/intellivision-stage/<package>/`
//! and compiles it to a WebAssembly MVP binary ready for CP1610 AOT compilation.

use crate::fit::{TARGET, workspace_metadata};
use crate::settings::Settings;
use anyhow::{Context, Result, ensure};
use builders::GameInfo;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SHIM_CARGO_TOML: &str = r#"# Generated Intellivision #![no_std] Wasm shim for {PACKAGE}.
[package]
name = "{SHIM_NAME}"
version = "0.0.0"
edition = "2024"
publish = false

[lib]
crate-type = ["cdylib"]

[dependencies]
{GAME_DEP}
{INTV_DEP}

[profile.release]
opt-level = "z"
lto = "thin"
codegen-units = 1
panic = "abort"
strip = "symbols"

[workspace]
"#;

const SHIM_LIB_RS: &str = r#"//! Generated `#![no_std]` Intellivision cartridge entry points for `{PACKAGE}`.
#![no_std]

extern crate alloc;

use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;

const ARENA_BYTES: usize = 65_536;
const HDR_BYTES: usize = 16;
const BLOCK_USED_BIT: usize = 1;

#[repr(align(16))]
struct AlignedMemory([u64; ARENA_BYTES / 8]);

struct CoalescingArena {
    mem: UnsafeCell<AlignedMemory>,
    ready: UnsafeCell<bool>,
    recycled: UnsafeCell<bool>,
}

// Single-threaded CP1610 / WebAssembly execution: zero concurrent threads.
unsafe impl Sync for CoalescingArena {}

impl CoalescingArena {
    const fn new() -> Self {
        CoalescingArena {
            mem: UnsafeCell::new(AlignedMemory([0; ARENA_BYTES / 8])),
            ready: UnsafeCell::new(false),
            recycled: UnsafeCell::new(false),
        }
    }

    unsafe fn base(&self) -> *mut u8 {
        unsafe { (*self.mem.get()).0.as_mut_ptr().cast::<u8>() }
    }

    unsafe fn ensure_init(&self) {
        unsafe {
            if !*self.ready.get() {
                let hdr = self.base().cast::<usize>();
                hdr.write(ARENA_BYTES);
                *self.ready.get() = true;
            }
        }
    }
}

unsafe impl GlobalAlloc for CoalescingArena {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        unsafe {
            self.ensure_init();
            let align = layout.align().max(16);
            let payload = (layout.size().max(1) + 15) & !15;
            let base = self.base();
            let mut off = 0usize;

            while off + HDR_BYTES <= ARENA_BYTES {
                let hdr_ptr = base.add(off).cast::<usize>();
                let raw = hdr_ptr.read();
                let used = (raw & BLOCK_USED_BIT) != 0;
                let mut blk_size = raw & !15usize;
                if blk_size == 0 {
                    break;
                }
                if !used {
                    while off + blk_size + HDR_BYTES <= ARENA_BYTES {
                        let next_ptr = base.add(off + blk_size).cast::<usize>();
                        let next_raw = next_ptr.read();
                        if (next_raw & BLOCK_USED_BIT) != 0 || (next_raw & !15usize) == 0 {
                            break;
                        }
                        blk_size += next_raw & !15usize;
                    }
                    hdr_ptr.write(blk_size);

                    let data_addr = base.add(off + HDR_BYTES) as usize;
                    let aligned_addr = (data_addr + align - 1) & !(align - 1);
                    let pad = aligned_addr - data_addr;
                    if pad == 0 && blk_size >= HDR_BYTES + payload {
                        let rem = blk_size - (HDR_BYTES + payload);
                        if rem >= 32 {
                            hdr_ptr.write((HDR_BYTES + payload) | BLOCK_USED_BIT);
                            base.add(off + HDR_BYTES + payload).cast::<usize>().write(rem);
                        } else {
                            hdr_ptr.write(blk_size | BLOCK_USED_BIT);
                        }
                        return base.add(off + HDR_BYTES);
                    } else if pad >= 32 && blk_size >= pad + HDR_BYTES + payload {
                        hdr_ptr.write(pad);
                        let split_off = off + pad;
                        let split_size = blk_size - pad;
                        let split_hdr = base.add(split_off).cast::<usize>();
                        let rem = split_size - (HDR_BYTES + payload);
                        if rem >= 32 {
                            split_hdr.write((HDR_BYTES + payload) | BLOCK_USED_BIT);
                            base.add(split_off + HDR_BYTES + payload)
                                .cast::<usize>()
                                .write(rem);
                        } else {
                            split_hdr.write(split_size | BLOCK_USED_BIT);
                        }
                        return base.add(split_off + HDR_BYTES);
                    }
                }
                off += blk_size;
            }
            core::ptr::null_mut()
        }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, _layout: Layout) {
        if ptr.is_null() {
            return;
        }
        unsafe {
            *self.recycled.get() = true;
            let hdr_ptr = ptr.sub(HDR_BYTES).cast::<usize>();
            let raw = hdr_ptr.read();
            hdr_ptr.write(raw & !BLOCK_USED_BIT);
        }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        unsafe {
            let p = self.alloc(layout);
            if !p.is_null() && *self.recycled.get() {
                core::ptr::write_bytes(p, 0, layout.size());
            }
            p
        }
    }
}

#[global_allocator]
static ALLOCATOR: CoalescingArena = CoalescingArena::new();

type TargetGame = {GAME_IDENT}::{GAME_TYPE};

struct RunnerCell(UnsafeCell<Option<intellivision::Runner<TargetGame>>>);
unsafe impl Sync for RunnerCell {}

static RUNNER: RunnerCell = RunnerCell(UnsafeCell::new(None));

#[unsafe(no_mangle)]
pub extern "C" fn intv_boot() {
    let cfg = <TargetGame as intellivision::game::Game>::Config::default();
    let Ok(runner) = intellivision::Runner::<TargetGame>::new(cfg, 1) else {
        core::arch::wasm32::unreachable();
    };
    unsafe {
        *RUNNER.0.get() = Some(runner);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn intv_step(controllers: u32) -> u32 {
    let p1_port = !(controllers as u8);
    let p2_port = !((controllers >> 8) as u8);
    let runner = unsafe {
        match (*RUNNER.0.get()).as_mut() {
            Some(r) => r,
            None => core::arch::wasm32::unreachable(),
        }
    };
    let words = runner.step_ports(p1_port, p2_port);
    core::ptr::from_ref(words) as usize as u32
}

#[unsafe(no_mangle)]
pub extern "C" fn intv_stic_ptr() -> u32 {
    let runner = unsafe {
        match (*RUNNER.0.get()).as_ref() {
            Some(r) => r,
            None => core::arch::wasm32::unreachable(),
        }
    };
    core::ptr::from_ref(runner.hardware_words()) as usize as u32
}

#[panic_handler]
fn on_panic(_: &core::panic::PanicInfo<'_>) -> ! {
    core::arch::wasm32::unreachable()
}
"#;

/// Stages the `#![no_std]` shim crate under `<game.root>/target/intellivision-stage/<package>/`, compiles it to
/// `wasm32-unknown-unknown`, and returns the compiled `.wasm` bytes.
pub(crate) fn build_game_wasm(game: &GameInfo, settings: &Settings) -> Result<Vec<u8>> {
    let stage_dir = game
        .root
        .join("target")
        .join("intellivision-stage")
        .join(&game.package);
    fs::create_dir_all(stage_dir.join("src"))
        .with_context(|| format!("creating {}", stage_dir.display()))?;

    let shim_name = format!("{}_intv_shim", game.package.replace('-', "_"));
    let game_ident = game.package.replace('-', "_");
    let feats = if settings.features.is_empty() {
        String::new()
    } else {
        let quoted: Vec<String> = settings.features.iter().map(|f| format!("{f:?}")).collect();
        format!(", features = [{}]", quoted.join(", "))
    };
    let game_path = slashes(&game.dir);
    let game_dep = format!(
        "{} = {{ path = {game_path:?}, default-features = false{feats} }}",
        game.package
    );
    let intv_dep = resolve_intellivision_dep(game)?;

    let cargo_toml = SHIM_CARGO_TOML
        .replace("{PACKAGE}", &game.package)
        .replace("{SHIM_NAME}", &shim_name)
        .replace("{GAME_DEP}", &game_dep)
        .replace("{INTV_DEP}", &intv_dep);
    let lib_rs = SHIM_LIB_RS
        .replace("{PACKAGE}", &game.package)
        .replace("{GAME_IDENT}", &game_ident)
        .replace("{GAME_TYPE}", &settings.game_type);

    fs::write(stage_dir.join("Cargo.toml"), cargo_toml)?;
    fs::write(stage_dir.join("src/lib.rs"), lib_rs)?;

    let root_lock = game.root.join("Cargo.lock");
    if root_lock.is_file() {
        fs::copy(&root_lock, stage_dir.join("Cargo.lock"))?;
    }

    let cargo_bin = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut cmd = Command::new(cargo_bin);
    cmd.current_dir(&stage_dir)
        .args([
            "rustc",
            "--release",
            "--lib",
            "--target",
            TARGET,
            "--",
            "-C",
            "target-cpu=mvp",
            "-C",
            "link-arg=--stack-first",
            "-C",
            "link-arg=-zstack-size=65536",
            "-C",
            "link-arg=--max-memory=524288",
        ])
        .env("CARGO_INCREMENTAL", "0");

    for var in [
        "CARGO_TARGET_DIR",
        "CARGO_BUILD_TARGET",
        "RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
    ] {
        cmd.env_remove(var);
    }

    let out = cmd
        .output()
        .context("failed to run cargo rustc for Intellivision Wasm stage")?;
    ensure!(
        out.status.success(),
        "compiling {} for Intellivision failed:\n{}",
        game.package,
        String::from_utf8_lossy(&out.stderr).trim()
    );

    let wasm_file = stage_dir
        .join("target")
        .join(TARGET)
        .join("release")
        .join(format!("{shim_name}.wasm"));
    let wasm_bytes =
        fs::read(&wasm_file).with_context(|| format!("reading {}", wasm_file.display()))?;

    // Reclaim staged build artifacts promptly so parallel worktrees keep plenty of free disk space.
    let _ = fs::remove_dir_all(stage_dir.join("target"));

    Ok(wasm_bytes)
}

fn resolve_intellivision_dep(game: &GameInfo) -> Result<String> {
    let local_sibling = game.root.join("crates/intellivision");
    if local_sibling.join("Cargo.toml").is_file() {
        let p = slashes(&local_sibling);
        return Ok(format!(
            "intellivision = {{ path = {p:?}, default-features = false }}"
        ));
    }

    let meta = workspace_metadata(game)?;
    let pkgs = meta["packages"]
        .as_array()
        .context("missing packages in cargo metadata")?;
    if let Some(intv) = pkgs.iter().find(|p| p["name"] == "intellivision") {
        let folder = intv["manifest_path"]
            .as_str()
            .and_then(|p| Path::new(p).parent())
            .context("intellivision manifest has no parent folder")?;
        let keys = devtools::engine_source::keys(intv["source"].as_str(), &slashes(folder))?;
        return Ok(format!(
            "intellivision = {{ {keys}, default-features = false }}"
        ));
    }

    let game_crate = pkgs
        .iter()
        .find(|p| p["name"] == "game")
        .with_context(|| format!("{} must depend on `intellivision` or `game`", game.package))?;
    let game_folder = PathBuf::from(
        game_crate["manifest_path"]
            .as_str()
            .context("game manifest missing")?,
    );
    let sibling = game_folder
        .parent()
        .and_then(Path::parent)
        .map(|crates| crates.join("intellivision"))
        .context("cannot locate sibling intellivision crate")?;
    let keys = devtools::engine_source::keys(game_crate["source"].as_str(), &slashes(&sibling))?;
    Ok(format!(
        "intellivision = {{ {keys}, default-features = false }}"
    ))
}

fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}
