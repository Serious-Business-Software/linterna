//! What the builder says to run when a game has no Android project yet works for a game in its own repository.

use build_android::Android;
use builders::{Builder, conformance};

#[test]
fn the_command_that_writes_the_project_names_the_games_repository() {
    let dir = std::env::temp_dir().join(format!("build-android-setup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let game = conformance::sample_game(&dir).unwrap();
    let needs = Android.needs(&game, &game.release(true).unwrap());
    let _ = std::fs::remove_dir_all(&dir);
    let signing = needs.iter().find(|n| n.what.contains("signing.properties"));
    let fix = &signing.unwrap().fix;
    let command = format!(
        "`cargo xtask release coin_rush --path {:?} --platform android --unsigned`",
        dir.display().to_string()
    );
    assert!(fix.contains(&command), "{command}\n{fix}");
}
