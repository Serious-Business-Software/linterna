use app::cli::{Subcommands, Tool};
use clap::Parser;

#[test]
fn shell_and_its_optional_save_slot_are_explicit_play_flags() {
    let bare = Tool::try_parse_from(["linterna", "play", "lantern"]).unwrap();
    let Subcommands::Play(bare) = bare.command else {
        panic!("expected play")
    };
    assert!(!bare.shell);
    assert_eq!(bare.save_slot, None);

    let opt_in = Tool::try_parse_from([
        "linterna",
        "play",
        "lantern",
        "--shell",
        "--save-slot",
        "maze",
    ])
    .unwrap();
    let Subcommands::Play(opt_in) = opt_in.command else {
        panic!("expected play")
    };
    assert!(opt_in.shell);
    assert_eq!(opt_in.save_slot.as_deref(), Some("maze"));

    assert!(Tool::try_parse_from(["linterna", "play", "lantern", "--save-slot", "maze"]).is_err());
    assert!(
        Tool::try_parse_from(["linterna", "game-run", "lantern", "--ticks", "2", "--shell"])
            .is_err()
    );
}
