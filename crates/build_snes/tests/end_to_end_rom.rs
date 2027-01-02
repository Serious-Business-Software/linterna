//! Builds Star Knight as a `.sfc` cartridge and plays it in the emulator: its speed, its pictures beside those of the
//! same game on a computer, its sounds, and its saves.

use build_snes::emulator::SnesEmulator;
use build_snes::kernel::STEPS;
use build_snes::{LoRomHeader, Snes};
use builders::{Builder, GameInfo, Signing};
use snes::game::Event;
use snes::keys;
use snes::ppu::{OamSprite, unpack_oam_entry};
use snes::render::render_rgba;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT_OUT: AtomicU32 = AtomicU32::new(0);

fn temp_out(tag: &str) -> PathBuf {
    let n = NEXT_OUT.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("build-snes-rom-{tag}-{pid}-{n}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The cartridge, which takes a while to build, so all tests use the same.
fn rom() -> Vec<u8> {
    static ROM: OnceLock<Vec<u8>> = OnceLock::new();
    ROM.get_or_init(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let root = std::fs::canonicalize(root).unwrap();
        let game = GameInfo::load(&root, "star_knight").unwrap();
        let release = game.release(false).unwrap();
        let builder = Snes::default();
        let needs = builder.needs(&game, &release);
        assert!(needs.is_empty(), "{needs:?}");
        builder.prepare(&game, &release).unwrap();

        let out = temp_out("star-knight");
        let artifacts = builder.build(&game, &release, &out).unwrap();
        assert_eq!(artifacts.len(), 1);
        let name = format!("StarKnight-{}-{}.sfc", release.version, release.build);
        assert_eq!(artifacts[0].path, PathBuf::from(name));
        assert_eq!(artifacts[0].kind, "sfc");
        assert_eq!(artifacts[0].signing, Signing::NotNeeded);
        let rom = std::fs::read(out.join(&artifacts[0].path)).unwrap();
        let _ = std::fs::remove_dir_all(&out);
        rom
    })
    .clone()
}

/// Switches the console on, with something in its memory, and waits for the first picture.
fn switched_on(battery: Option<&[u8]>) -> SnesEmulator {
    let mut emu = SnesEmulator::power_on(rom(), 0x55, battery);
    emu.boot().unwrap();
    for _ in 0..4 {
        emu.step_frame(0, 0).unwrap();
        if emu.ppu().inidisp() == 0x0F {
            return emu;
        }
    }
    panic!("the screen stays off");
}

/// How many steps the game has done.
fn steps(emu: &SnesEmulator) -> u32 {
    let at = (STEPS & 0xFFFF) as usize;
    u32::from(u16::from_le_bytes([emu.wram()[at], emu.wram()[at + 1]]))
}

/// Holds `pad` for this many refreshes of the picture, or a few more until the game waits.
fn play(emu: &mut SnesEmulator, pad: u16, refreshes: u64) {
    let mut done = 0;
    while done < refreshes {
        done += emu.step_frame(pad, 0).unwrap().refreshes;
    }
}

fn sprites(emu: &SnesEmulator) -> Vec<OamSprite> {
    let all = (0..128).map(|i| unpack_oam_entry(emu.ppu().oam(), i));
    all.filter(|sprite| sprite.y < 224).collect()
}

/// The ship starts with its middle at 48, 112.
fn ship_at_start(emu: &SnesEmulator) -> OamSprite {
    let sprites = sprites(emu);
    let ship = sprites
        .iter()
        .find(|s| (s.x, s.y, s.large) == (40, 104, true));
    *ship.unwrap_or_else(|| panic!("no ship in {sprites:?}"))
}

/// The line of text with the score.
fn score(emu: &SnesEmulator) -> Vec<u16> {
    (0..32).map(|x| emu.ppu().vram_word(0x3820 + x)).collect()
}

#[test]
fn the_cartridge_has_a_right_header() {
    let rom = rom();
    assert!(rom.len() >= 256 * 1024 && rom.len().is_power_of_two());
    let header = LoRomHeader::read(&rom).unwrap();
    assert_eq!(&header.title, b"STAR KNIGHT          ");
    assert_eq!(header.map_mode, 0x30);
    assert_eq!(header.cartridge_type, 0x02);
    assert_eq!(header.sram_size_code, 3, "8 KiB");
    assert_eq!(header.checksum ^ header.complement, 0xFFFF);
    let sum = rom
        .iter()
        .fold(0u16, |sum, b| sum.wrapping_add(u16::from(*b)));
    assert_eq!(header.checksum, sum);
}

#[test]
fn the_ship_flies_and_shoots() {
    let mut emu = switched_on(None);
    assert!(!emu.cpu().emulation_mode());
    assert!(emu.apu().driver_running());
    assert_eq!((emu.ppu().bg_mode(), emu.ppu().tm()), (0x09, 0x15));
    let (ship, before) = (ship_at_start(&emu), score(&emu));
    assert!(before.iter().any(|w| w & 0x2000 != 0 && w & 0x03FF != 0));

    play(&mut emu, keys::RIGHT | keys::A, 2);
    play(&mut emu, keys::RIGHT, 28);
    let moved: Vec<i16> = sprites(&emu)
        .iter()
        .filter(|s| s.large && s.tile == ship.tile)
        .map(|s| s.x)
        .collect();
    assert_eq!(moved.len(), 1, "there is one ship");
    assert!(moved[0] > ship.x + 20, "from {} to {}", ship.x, moved[0]);
    assert_ne!(score(&emu), before, "the first comet is hit");
    let lit = emu.render_rgba();
    let lit = lit
        .chunks_exact(4)
        .filter(|p| p[..3].iter().any(|c| *c > 80));
    assert!(lit.count() > 200);
}

/// Plays with `pad` held, and returns how many refreshes of the picture 100 steps take.
fn refreshes_for_100_steps(pad: u16) -> u64 {
    let mut emu = switched_on(None);
    play(&mut emu, pad, 20);
    emu.take_transfers();
    let (before, refreshes) = (steps(&emu), 360);
    play(&mut emu, pad, refreshes);
    let done = u64::from(steps(&emu) - before);
    let transfers = emu.take_transfers();
    assert_eq!(transfers.dropped, 0, "{transfers:?}");
    refreshes * 100 / done
}

/// The limits are a little above what was measured: 1.37 seconds, and 200 refreshes for 100 steps, or 30 pictures a
/// second. Shots and sparks all the time now and then take a third refresh: 218 for 100 steps. If this fails, the game
/// has become slower for who plays it.
#[test]
fn it_starts_at_once_and_shows_thirty_pictures_a_second() {
    let mut emu = SnesEmulator::power_on(rom(), 0x55, None);
    let boot = emu.boot().unwrap();
    assert!(boot.seconds() < 1.5, "{} seconds", boot.seconds());
    let flying = refreshes_for_100_steps(keys::RIGHT);
    assert!(flying <= 204, "{flying} refreshes for 100 steps");
    let shooting = refreshes_for_100_steps(keys::A);
    assert!(shooting <= 225, "{shooting} refreshes for 100 steps");
}

/// Plays with the same buttons on a computer, one tick for each refresh. The cartridge draws fewer pictures and skips
/// no tick, so each of its pictures is one of the computer's, in the same order.
#[test]
fn the_pictures_are_those_of_a_computer() {
    let pad = keys::RIGHT | keys::A;
    let mut computer = star_knight::runner(1).unwrap();
    let mut pictures = vec![render_rgba(computer.ppu_frame())];
    let refreshes = 120;
    for _ in 0..refreshes + 8 {
        computer.step_vblank(u32::from(pad), 0, 1);
        pictures.push(render_rgba(computer.ppu_frame()));
    }

    let mut emu = switched_on(None);
    let mut at = 0;
    let (mut done, mut shown) = (0, 0);
    while done < refreshes {
        let picture = emu.render_rgba();
        let found = pictures[at..].iter().position(|p| *p == picture);
        at += found
            .unwrap_or_else(|| panic!("the picture after {done} refreshes is not one after {at}"));
        shown += usize::from(found != Some(0));
        done += emu.step_frame(pad, 0).unwrap().refreshes as usize;
    }
    assert!(shown > 40, "{shown} pictures");
    assert!(at + 8 > refreshes, "tick {at} after {refreshes} refreshes");
}

#[test]
fn the_games_own_sounds_come_out_of_the_cartridge() {
    let mut emu = switched_on(None);
    play(&mut emu, keys::A, 2);
    play(&mut emu, 0, 40);
    // The pitch of the sound chip is 16 times that of a sound.
    let played = emu.apu().commands_played().iter();
    let played: Vec<_> = played.map(|p| (p.voice, p.pitch, p.vol_l)).collect();
    let mut sounds = star_knight::sounds();
    let wanted = ["laser", "hit"].map(|kind| {
        let (id, value) = (0, 0);
        let sound = sounds.synthesize(Event { kind, id, value }).unwrap();
        (sound.voice, u16::from(sound.pitch) * 16, sound.volume)
    });
    assert_eq!(played[..2], wanted);
}

#[test]
fn a_save_is_still_there_after_the_power_was_off() {
    let mut emu = switched_on(None);
    let nothing = score(&emu);
    play(&mut emu, keys::A, 2);
    play(&mut emu, 0, 40);
    let saved = score(&emu);
    assert_ne!(saved, nothing);
    play(&mut emu, keys::START, 4);
    play(&mut emu, 0, 20);
    let battery = emu.sram()[..0x2000].to_vec();

    let mut emu = switched_on(Some(&battery));
    assert_eq!(score(&emu), nothing, "a new game starts");
    play(&mut emu, keys::SELECT, 4);
    play(&mut emu, 0, 8);
    assert_eq!(score(&emu), saved, "the save is loaded");
}
