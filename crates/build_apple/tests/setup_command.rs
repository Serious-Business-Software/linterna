//! What a builder says to run when a game has no project yet works in the game's own repository, with or without an
//! `xtask` of its own there.

use build_apple::{Ios, Mac, Tools};
use builders::{Builder, GameInfo, conformance};

fn team_fix(builder: &dyn Builder, game: &GameInfo) -> String {
    let needs = builder.needs(game, &game.release(true).unwrap());
    let team = needs.iter().find(|n| n.what.contains("team id"));
    team.unwrap().fix.clone()
}

#[test]
fn the_command_that_writes_a_project_names_the_games_repository() {
    let dir = std::env::temp_dir().join(format!("build-apple-setup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let game = conformance::sample_game(&dir).unwrap();
    let tools = Tools {
        mac: true,
        xcodebuild: "no-such-xcodebuild".into(),
        xcodegen: "no-such-xcodegen".into(),
        ditto: "no-such-ditto".into(),
    };
    let ios = Ios::with_tools(tools.clone());
    let mac = Mac::with_tools(tools);
    let builders: [&dyn Builder; 2] = [&ios, &mac];
    for builder in builders {
        let platform = builder.platform();
        let command = |path: &str| {
            format!("`cargo xtask release coin_rush{path} --platform {platform} --unsigned`")
        };
        let from_the_engine = command(&format!(" --path {:?}", dir.display().to_string()));
        let fix = team_fix(builder, &game);
        assert!(fix.contains(&from_the_engine), "{from_the_engine}\n{fix}");

        std::fs::create_dir_all(dir.join("xtask")).unwrap();
        let fix = team_fix(builder, &game);
        assert!(fix.contains(&command("")), "{fix}");
        std::fs::remove_dir_all(dir.join("xtask")).unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}
