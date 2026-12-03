use app::cli::bundled_game;
use std::path::Path;

#[test]
fn bundled_executable_selects_its_game() {
    for (path, game) in [
        ("/Applications/Pong.app/Contents/MacOS/pong", "pong"),
        ("/Games/My Lantern.app/Contents/MacOS/lantern", "lantern"),
    ] {
        assert_eq!(bundled_game(Path::new(path)), Some(game));
    }
}

#[test]
fn regular_binaries_and_unknown_games_keep_the_normal_cli() {
    for path in [
        "/tmp/target/release/linterna",
        "/tmp/pong",
        "/tmp/Pong/Contents/MacOS/pong",
        "/tmp/Pong.app/Resources/MacOS/pong",
        "/tmp/Pong.app/Contents/Resources/pong",
        "/tmp/Pong.app/Contents/MacOS/unknown",
    ] {
        assert_eq!(bundled_game(Path::new(path)), None, "{path}");
    }
}
