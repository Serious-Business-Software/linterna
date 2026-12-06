//! CLI option parsing for `linterna play` bindings, audio, and mute flags.

use app::cli::{Subcommands, Tool};
use clap::Parser;
use std::path::PathBuf;

#[test]
fn play_accepts_bindings_audio_and_mute_flags() {
    let tool = Tool::try_parse_from([
        "linterna",
        "play",
        "pong",
        "--bindings",
        "b.json",
        "--audio",
        "a.json",
        "--mute",
    ])
    .unwrap();
    match tool.command {
        Subcommands::Play(args) => {
            assert_eq!(args.game, "pong");
            assert_eq!(args.bindings, Some(PathBuf::from("b.json")));
            assert_eq!(args.audio, Some(PathBuf::from("a.json")));
            assert!(args.mute);
        }
        _ => panic!("expected Play subcommand"),
    }
}
