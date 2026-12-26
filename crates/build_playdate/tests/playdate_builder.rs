//! What a Playdate release says is missing, what it asks the project outside this repository for, and what it hands on.

mod support;

use build_playdate::{Playdate, Tools};
use builders::{Builder, GameInfo, Need, Signing, conformance};
use support::{folder, game, put};

/// A project whose `package_game` keeps the request and the variables it was run with in the folder it makes, or fails
/// for a game by Nobody.
const PRETEND: &str = r#"
fn main() {
    let file = std::env::args().nth(1).unwrap();
    let request = std::fs::read_to_string(file).unwrap();
    if request.contains("Nobody") {
        std::process::exit(1);
    }
    let (_, to) = request.split_once("\"to\": \"").unwrap();
    let to = std::path::Path::new(to.split('"').next().unwrap());
    std::fs::create_dir(to).unwrap();
    std::fs::write(to.join("request.json"), &request).unwrap();
    let kit = std::env::var("PLAYDATE_SDK_PATH").unwrap();
    std::fs::write(to.join("kit"), kit).unwrap();
}
"#;

fn tools() -> Tools {
    let project = folder("project");
    let manifest = "[package]\nname = \"package_game\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[workspace]\n";
    put(&project, "Cargo.toml", manifest);
    let lock = "version = 4\n\n[[package]]\nname = \"package_game\"\nversion = \"0.0.0\"\n";
    put(&project, "Cargo.lock", lock);
    put(&project, "src/main.rs", PRETEND);
    put(&project, "builder.json", "{ \"interface\": 1 }\n");
    let kit = folder("kit");
    put(&kit, "C_API/pd_api.h", "");
    put(&kit, "bin/pdc", "");
    Tools {
        host_os: "macos",
        project: Some(project),
        kit: Some(kit),
        toolchain: |_| Vec::new(),
    }
}

fn needs(tools: Tools, game: &GameInfo) -> Vec<String> {
    let release = game.release(true).unwrap();
    let needs = Playdate::with_tools(tools).needs(game, &release);
    needs
        .iter()
        .map(|n| format!("{}. {}", n.what, n.fix))
        .collect()
}

#[test]
fn it_holds_to_the_contract_of_a_builder() {
    let builder = Playdate::with_tools(tools());
    assert_eq!(builder.platform(), "playdate");
    conformance::check(&builder, &game("")).unwrap();
    conformance::check(&Playdate::default(), &game("")).unwrap();
}

#[test]
fn a_machine_with_everything_lacks_nothing() {
    assert_eq!(needs(tools(), &game("")), [""; 0]);
}

#[test]
fn it_says_what_is_missing_and_what_to_do() {
    let game = game("");
    let whole = tools();
    let only = |tools: Tools, starts: &str, fix: &str| {
        let found = needs(tools, &game);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].starts_with(starts) && found[0].contains(fix),
            "{found:?}"
        );
    };
    let project = |project| Tools {
        project,
        ..whole.clone()
    };
    let unset = "The project that runs games on a Playdate. ";
    only(project(None), unset, "Set LINTERNA_PLAYDATE_PROJECT");
    let empty = folder("empty");
    only(
        project(Some(empty.clone())),
        "The project that runs games on a Playdate: there is no builder.json in",
        "Set LINTERNA_PLAYDATE_PROJECT",
    );
    put(&empty, "builder.json", r#"{"interface": 2}"#);
    only(
        project(Some(empty.clone())),
        "A Playdate project with interface 1; the one in",
        "has 2",
    );
    let kit = |kit| Tools {
        kit,
        ..whole.clone()
    };
    only(kit(None), "The Playdate SDK. ", "set PLAYDATE_SDK_PATH");
    let gone = "The Playdate SDK, which is not in";
    only(kit(Some(empty)), gone, "https://play.date/dev");
    let target = Tools {
        toolchain: |_| vec![Need::new("Rust's target", "Add it.")],
        ..whole.clone()
    };
    only(target, "Rust's target", "Add it.");
    let linux = Tools {
        host_os: "linux",
        ..whole.clone()
    };
    only(linux, "A Mac", "Xcode");
}

#[test]
fn a_setting_that_cannot_be_used_is_a_need() {
    let found = needs(tools(), &game("playdate_name = 3"));
    assert_eq!(
        found,
        ["playdate_name must be one line of text, not 3. Fix it in Cargo.toml."]
    );
}

#[test]
fn the_project_is_asked_for_the_game_at_this_version() {
    let settings = "playdate_name = \"Coin Rush!\"\nplaydate_author = \"Me\"\nplaydate_description = \"Coins.\"\n\
                    playdate_bundle_id = \"com.example.coins\"\nplaydate_runner = \"coin_rush::small::start\"\n\
                    playdate_features = [\"small\"]\n[features]\nsmall = []\n";
    for (settings, own) in [(settings, true), ("", false)] {
        let game = game(settings);
        let tools = tools();
        let kit = tools.kit.clone().unwrap();
        let made = conformance::check_build(&Playdate::with_tools(tools), &game).unwrap();
        assert_eq!(made.len(), 1);
        assert_eq!(made[0].path.to_str(), Some("CoinRush-1.0.0-1.pdx"));
        assert_eq!(
            (made[0].kind.as_str(), made[0].signing),
            ("pdx", Signing::NotNeeded)
        );

        let out = game.root.join("dist/conformance/playdate");
        let files = std::fs::read_dir(&out).unwrap().count();
        assert_eq!(files, 1, "only the game is left there");
        let made = out.join(&made[0].path);
        let kept = |file: &str| std::fs::read_to_string(made.join(file)).unwrap();
        assert_eq!(kept("kit"), kit.to_str().unwrap());
        let request: serde_json::Value = serde_json::from_str(&kept("request.json")).unwrap();
        let handheld = game.root.join("crates/handheld");
        let mut expected = serde_json::json!({
            "interface": 1,
            "package": "coin_rush",
            "folder": game.dir,
            "lock": game.root.join("Cargo.lock"),
            "runner": "coin_rush::runner",
            "features": [],
            "handheld": format!("path = {handheld:?}"),
            "name": "Coin Rush",
            "author": "Linterna",
            "description": "Coin Rush",
            "id": "dev.seriousbusiness.coin_rush",
            "version": "1.0.0",
            "build": 1,
            "to": made,
        });
        if own {
            expected["runner"] = "coin_rush::small::start".into();
            expected["features"] = serde_json::json!(["small"]);
            expected["name"] = "Coin Rush!".into();
            expected["author"] = "Me".into();
            expected["description"] = "Coins.".into();
            expected["id"] = "com.example.coins".into();
        }
        assert_eq!(request, expected);
    }
}

#[test]
fn a_project_that_fails_fails_the_release() {
    let game = game("playdate_author = \"Nobody\"");
    let failed = conformance::check_build(&Playdate::with_tools(tools()), &game).unwrap_err();
    assert!(
        failed.to_string().contains("could not package the game"),
        "{failed}"
    );
}
