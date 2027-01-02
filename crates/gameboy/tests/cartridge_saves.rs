//! Saves on a cartridge: the game's state comes back after the console was off, also when it went off while saving.

use gameboy::apu::ApuState;
use gameboy::ppu::ABI_BYTES;
use gameboy::prelude::*;
use gameboy::saves::{MAX_SAVED_BYTES, SAVE_BYTES};
use gameboy::{CartridgeRunner, SaveBank, SaveFault, keys};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
struct TinyConfig {
    step_px: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct TinyState {
    x: i32,
    y: i32,
    coins: u32,
    step_px: i32,
    log: Vec<u8>,
}

struct TinyGame;

impl Game for TinyGame {
    type Config = TinyConfig;
    type State = TinyState;
    const NAME: &'static str = "tiny_gb";
    const TICK_RATE: u32 = 60;
    const SCREEN: Screen = Screen::new(160, 144);

    fn init(cfg: &TinyConfig, _seed: u32) -> Result<TinyState, ConfigError> {
        if cfg.step_px <= 0 {
            return Err(ConfigError::Invalid {
                field: "step_px".into(),
                problem: "must be positive".into(),
            });
        }
        Ok(TinyState {
            x: 0,
            y: 0,
            coins: 0,
            step_px: cfg.step_px,
            log: Vec::new(),
        })
    }

    fn tick(state: &mut TinyState, inputs: &Inputs, ctx: &mut TickCtx) {
        let p = inputs.players[0];
        state.x += i32::from(p.axis[0]) * state.step_px;
        state.y += i32::from(p.axis[1]) * state.step_px;
        if (p.buttons & buttons::ACTION) != 0 {
            state.coins += 1;
            ctx.emit("coin", 0, state.coins as i32);
        }
        if (p.buttons & buttons::START) != 0 {
            ctx.save_to(0);
        }
        if (p.buttons & buttons::BACK) != 0 {
            ctx.load_from(0);
        }
        if (p.buttons & buttons::SECONDARY) != 0 {
            ctx.delete_save(0);
        }
    }

    fn hash(state: &TinyState, h: &mut StateHasher) {
        h.write_i32(state.x);
        h.write_i32(state.y);
        h.write_u32(state.coins);
    }

    fn draw(_state: &TinyState, _out: &mut DrawList) {}
}

impl SaveGame for TinyGame {
    const SLOTS: &'static [&'static str] = &["slot_a"];
}

struct Console {
    runner: CartridgeRunner<TinyGame>,
    bank: SaveBank,
    abi: Vec<u8>,
}

/// A console with `sram` in its cartridge, just switched on.
fn console(sram: &[u8; SAVE_BYTES], seed: u32) -> Console {
    let runner = CartridgeRunner::new(TinyConfig { step_px: 4 }, seed).unwrap();
    let mut bank = SaveBank::new();
    *bank.bytes_mut() = *sram;
    Console {
        runner: runner.with_saves(),
        bank,
        abi: vec![0; ABI_BYTES],
    }
}

impl Console {
    /// Steps with each of `held` and writes what changed back to `sram`, as the kernel does.
    fn play(&mut self, held: &[u8], sram: &mut [u8; SAVE_BYTES]) {
        for &buttons in held {
            self.runner
                .vblank_step_saving(buttons, &mut self.abi, &mut self.bank);
            let half = match self.bank.take_changed() {
                0 => continue,
                1 => 0..SAVE_BYTES / 2,
                _ => SAVE_BYTES / 2..SAVE_BYTES,
            };
            sram[half.clone()].copy_from_slice(&self.bank.bytes()[half]);
        }
    }
}

/// What the RAM of a new cartridge may hold.
fn noise() -> [u8; SAVE_BYTES] {
    core::array::from_fn(|i| (i * 7 + i / 256) as u8)
}

#[test]
fn a_save_comes_back_after_the_console_was_off() {
    let mut sram = noise();
    let mut first = console(&sram, 7);
    first.play(&[keys::RIGHT, keys::A, keys::START, keys::RIGHT], &mut sram);
    let mut second = console(&sram, 99);
    second.play(&[keys::SELECT], &mut sram);
    assert_eq!(second.runner.save_fault(), None);
    assert_eq!(
        (second.runner.state().x, second.runner.state().coins),
        (4, 1)
    );
    assert_eq!(second.runner.tick_index(), 3);

    // It plays on like the first console did from there.
    let mut replay = console(&noise(), 7);
    replay.play(&[keys::RIGHT, keys::A, keys::START], &mut noise());
    replay.play(&[keys::A, keys::DOWN], &mut noise());
    second.play(&[keys::A, keys::DOWN], &mut sram);
    assert_eq!(second.runner.state(), replay.runner.state());
}

#[test]
fn a_new_cartridge_has_no_save_and_a_deleted_one_stays_gone() {
    let mut sram = noise();
    let mut console_1 = console(&sram, 7);
    console_1.play(&[keys::RIGHT, keys::SELECT], &mut sram);
    assert_eq!(console_1.runner.save_fault(), Some(SaveFault::NotFound));
    assert_eq!(console_1.runner.state().x, 4, "the game goes on");

    console_1.play(&[keys::START, 0, keys::B], &mut sram);
    assert_eq!(console_1.runner.save_fault(), None);
    let mut console_2 = console(&sram, 7);
    console_2.play(&[keys::SELECT], &mut sram);
    assert_eq!(console_2.runner.save_fault(), Some(SaveFault::NotFound));
}

#[test]
fn power_lost_while_saving_keeps_the_save_before() {
    let mut sram = noise();
    let mut playing = console(&sram, 7);
    playing.play(
        &[keys::RIGHT, keys::START, keys::RIGHT, keys::START],
        &mut sram,
    );
    let before = sram;
    playing.play(&[keys::RIGHT, keys::START], &mut sram);
    let changed: Vec<usize> = (0..SAVE_BYTES).filter(|&i| before[i] != sram[i]).collect();
    assert!(!changed.is_empty());
    for cut in changed {
        let mut torn = before;
        torn[..cut].copy_from_slice(&sram[..cut]);
        let mut after = console(&torn, 7);
        after.play(&[keys::SELECT], &mut torn);
        assert_eq!(after.runner.state().x, 8, "cut at {cut}");
    }
}

#[test]
fn two_changes_before_the_kernel_copies_leave_the_half_on_the_cartridge_alone() {
    let mut bank = SaveBank::new();
    bank.write(0, Some(b"old")).unwrap();
    assert_eq!(bank.take_changed(), 1);
    let on_cartridge = bank.bytes()[..SAVE_BYTES / 2].to_vec();
    bank.write(0, Some(b"new")).unwrap();
    bank.write(1, Some(b"more")).unwrap();
    assert_eq!(bank.take_changed(), 2);
    assert_eq!(bank.take_changed(), 0);
    assert_eq!(bank.bytes()[..SAVE_BYTES / 2], on_cartridge);
    assert_eq!(bank.read(0), Some(&b"new"[..]));
    assert_eq!(bank.read(1), Some(&b"more"[..]));
}

#[test]
fn saves_that_do_not_fit_are_refused_and_the_old_one_stays() {
    let mut bank = SaveBank::new();
    bank.write(0, Some(&[1; MAX_SAVED_BYTES - 3])).unwrap();
    bank.take_changed();
    assert_eq!(bank.write(1, Some(&[])), Err(SaveFault::Full));
    assert_eq!(bank.write(0, Some(&[2; 1 << 16])), Err(SaveFault::Full));
    assert_eq!(bank.take_changed(), 0);
    assert_eq!(bank.read(0).map(<[u8]>::len), Some(MAX_SAVED_BYTES - 3));
}

#[test]
fn saving_loading_and_deleting_make_no_sound() {
    let mut ctx = TickCtx::new(1, 0);
    ctx.save_to(0);
    ctx.load_from(0);
    ctx.delete_save(0);
    assert_eq!(ApuState::from_events(ctx.events()).triggered, 0);
}
