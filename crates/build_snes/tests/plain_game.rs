//! A game that has no saves, no sounds of its own and no settings builds and runs as it is.

use build_snes::Snes;
use build_snes::emulator::SnesEmulator;
use builders::{Builder, GameInfo};
use snes::keys;
use snes::ppu::unpack_oam_entry;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT_DIR: AtomicU32 = AtomicU32::new(0);

const WORKSPACE: &str = "[workspace]\nmembers = [\"crates/dot\"]\nresolver = \"2\"\n";

const MANIFEST: &str = r#"[package]
name = "dot"
version = "0.1.0"
edition = "2021"

[package.metadata.linterna]
snes_game = "Dot"

[dependencies]
snes = { path = "SNES", default-features = false }
serde = { version = "1", default-features = false, features = ["alloc", "derive"] }
schemars = { version = "1", default-features = false, features = ["derive"] }
"#;

/// A dot of 8 pixels that goes right, and saves on a button although it cannot.
const GAME: &str = r#"#![no_std]
use serde::{Deserialize, Serialize};
use snes::prelude::*;

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Config {}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    x: i32,
}

pub struct Dot;

impl Game for Dot {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "dot";
    const TICK_RATE: u32 = 60;
    const SCREEN: Screen = Screen { size: [256, 224], ..Screen::LANDSCAPE };

    fn init(_: &Config, _: u32) -> Result<State, ConfigError> {
        Ok(State { x: 40 })
    }

    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        state.x += i32::from(inputs.players[0].axis[0]);
        if inputs.players[0].buttons & buttons::START != 0 {
            ctx.save_to(0);
        }
    }

    fn hash(state: &State, h: &mut StateHasher) {
        h.write(&state.x);
    }

    fn draw(state: &State, out: &mut DrawList) {
        out.push_in(
            Space::Screen,
            1,
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(Fx::from_int(state.x), Fx::from_int(50)),
                half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
                color: Color::Green,
            },
        );
    }

    fn view(_: &State) -> View {
        View { center: WorldPos::default(), half_height: Fx::from_int(112) }
    }
}
"#;

fn workspace() -> PathBuf {
    let n = NEXT_DIR.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("build-snes-plain-{pid}-{n}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("crates/dot/src")).unwrap();
    let dir = std::fs::canonicalize(&dir).unwrap();
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let snes = crates.join("snes").to_string_lossy().replace('\\', "/");
    std::fs::write(dir.join("Cargo.toml"), WORKSPACE).unwrap();
    // The same versions as here, so that nothing has to be downloaded.
    std::fs::copy(crates.join("../Cargo.lock"), dir.join("Cargo.lock")).unwrap();
    let manifest = MANIFEST.replace("SNES", &snes);
    std::fs::write(dir.join("crates/dot/Cargo.toml"), manifest).unwrap();
    std::fs::write(dir.join("crates/dot/src/lib.rs"), GAME).unwrap();
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .current_dir(&dir)
        .args(["update", "--workspace", "--offline"])
        .output()
        .unwrap();
    let why = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{why}");
    dir
}

#[test]
fn a_game_without_saves_or_sounds_builds_and_runs() {
    let dir = workspace();
    let game = GameInfo::load(&dir, "dot").unwrap();
    let release = game.release(false).unwrap();
    let out = dir.join("out");
    let artifacts = Snes::default().build(&game, &release, &out).unwrap();
    let rom = std::fs::read(out.join(&artifacts[0].path)).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();

    let mut emu = SnesEmulator::power_on(rom, 0xAA, Some(&[0x33; 0x2000]));
    emu.boot().unwrap();
    let mut play = |pad, times| {
        for _ in 0..times {
            emu.step_frame(pad, 0).unwrap();
        }
        let all = (0..128).map(|i| unpack_oam_entry(emu.ppu().oam(), i));
        let dots: Vec<i16> = all.filter(|s| s.y < 224).map(|s| s.x).collect();
        (dots, emu.sram()[..0x2000] == [0x33; 0x2000])
    };
    let (before, _) = play(0, 4);
    assert_eq!(before, [36]);
    play(keys::START, 4);
    let (after, untouched) = play(keys::RIGHT, 20);
    assert!(after.len() == 1 && after[0] > 45, "{after:?}");
    assert!(untouched, "the cartridge RAM of a game without saves");
}
