//! The kernel sets the four shades of the first Game Boy only, so a cartridge has to ask a Game Boy Color for those.

use build_gameboy::Settings;
use build_gameboy::header::CgbMode;
use builders::GameInfo;
use std::path::Path;

#[test]
fn a_cartridge_does_not_ask_for_color_unless_told_to() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let game = GameInfo::load(root, "pocket_coin").unwrap();
    assert_eq!(Settings::of(&game).unwrap().cgb, CgbMode::DmgOnly);
}
