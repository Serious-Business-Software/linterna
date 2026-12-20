//! MD-13, conformance test 19: Dodge without packs plays exactly as before; with the `dodge-tougher` pack it reads
//! its tuning from the pack, the pack's mod changes play, the run replays, and the committed `.wasm` is the
//! committed `.wat` compiled (mods and runtime content contract, rules 10, 14, 18, 20 and 22).

use linterna::game::content::{ContentLibrary, ContentSet, Limits, Pack};
use linterna::game::replay::verify_in;
use linterna::prelude::*;
use samples::dodge::{DODGE_MODS, Dodge, DodgeConfig};
use std::path::PathBuf;

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("packs/dodge-tougher")
}

fn pack() -> Pack {
    Pack::from_folder(&folder(), &Limits::DEFAULT).unwrap()
}

fn tougher() -> Session<Dodge> {
    let set = ContentSet::new("dodge", vec![pack()], &Limits::DEFAULT).unwrap();
    Session::<Dodge>::with_content(DodgeConfig::default(), 5, None, set, 60).unwrap()
}

/// The module's bytes without custom sections (names, producers), so a `wat` update that changes only metadata
/// does not matter.
fn code_only(wasm: &[u8]) -> Vec<u8> {
    let (mut out, mut at) = (wasm[..8].to_vec(), 8);
    while at < wasm.len() {
        let (id, mut len, mut shift, mut end) = (wasm[at], 0usize, 0, at + 1);
        loop {
            let byte = wasm[end];
            len |= usize::from(byte & 0x7f) << shift;
            (shift, end) = (shift + 7, end + 1);
            if byte & 0x80 == 0 {
                break;
            }
        }
        if id != 0 {
            out.extend_from_slice(&wasm[at..end + len]);
        }
        at = end + len;
    }
    out
}

#[test]
fn without_packs_dodge_is_unchanged() {
    let mut plain = Session::<Dodge>::new(DodgeConfig::default(), 5, 60).unwrap();
    let mut empty =
        Session::<Dodge>::with_content(DodgeConfig::default(), 5, None, ContentSet::empty(), 60)
            .unwrap();
    for _ in 0..200 {
        assert_eq!(
            plain.step(&Inputs::default()),
            empty.step(&Inputs::default())
        );
    }
    let json = plain.state_json().unwrap();
    assert!(
        json.get("mods").is_none(),
        "no mods field in the state without mods"
    );
}

#[test]
fn the_pack_retunes_dodge_and_its_mod_adds_chasers() {
    let mut s = tougher();
    assert_eq!(s.state().config.spawn_every, 30);
    assert_eq!(s.state().config.chaser_speed, Fx(6554));
    assert_eq!(s.state().mods.slots().len(), 1);
    assert_eq!(s.state().mods.fault(0), None);
    for _ in 0..60 {
        s.step(&Inputs::default());
    }
    assert_eq!(s.state().chasers.len(), 2, "spawns at 0 and 30");
    s.step(&Inputs::default());
    assert_eq!(
        s.state().chasers.len(),
        4,
        "the regular spawn at 60 and the flanker's"
    );
    let origin = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
    let flanker = |c: &&samples::dodge::Chaser| {
        let at = c.pos - origin;
        at.x > Fx::from_int(15) && at.y.abs() < Fx::ONE
    };
    assert!(
        s.state().chasers.iter().any(|c| flanker(&c)),
        "the flanker comes from the right, level with the player"
    );
    assert!(s.state_json().unwrap()["mods"]["slots"][0]["name"] == "flanker");
}

#[test]
fn a_run_with_the_pack_replays() {
    let mut s = tougher();
    for t in 0..400u32 {
        let mut input = Inputs::default();
        input.players[0].axis = [((t / 40) % 3) as i8 - 1, ((t / 25) % 3) as i8 - 1];
        s.step(&input);
    }
    let mut library = ContentLibrary::new();
    library.add(pack());
    assert_eq!(verify_in::<Dodge>(&s.record(), &library).unwrap(), None);
}

#[test]
fn the_committed_module_is_the_committed_source() {
    let wat = std::fs::read_to_string(folder().join("mods/flanker.wat")).unwrap();
    let wasm = std::fs::read(folder().join("mods/flanker.wasm")).unwrap();
    assert_eq!(code_only(&wasm), code_only(&wat::parse_str(&wat).unwrap()));
    assert_eq!(
        linterna::mods::check_all(&DODGE_MODS, tougher().content()),
        vec![Ok(())]
    );
}
