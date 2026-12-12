//! The pure parts of `cargo xtask downstream`: the list of game repositories, where each is cloned, which engine
//! packages a game names, and the `[patch]` config that points them at this checkout.

use std::path::Path;
use xtask::downstream::{ENGINE_GIT, Repo, clone_dir, engine_packages, parse_repos, patch_toml};

#[test]
fn the_repo_list_reads_a_name_and_a_url_per_line_with_an_optional_branch() {
    let text = "# game repositories\n\nwarren git@github.com:Org/warren.git\n  survival  git@github.com:Org/survival.git  main  \n";
    let repos = parse_repos(text).unwrap();
    assert_eq!(
        repos,
        vec![
            Repo {
                name: "warren".into(),
                url: "git@github.com:Org/warren.git".into(),
                branch: "develop".into()
            },
            Repo {
                name: "survival".into(),
                url: "git@github.com:Org/survival.git".into(),
                branch: "main".into()
            },
        ]
    );
    let err = parse_repos("lonely\n").unwrap_err().to_string();
    assert!(err.contains("line 1") && err.contains("lonely"), "{err}");
    assert!(parse_repos("a b c d\n").is_err());
    assert!(
        parse_repos("a ../b\n").is_err(),
        "a url must not be a local path"
    );
    assert!(
        parse_repos("../a git@github.com:Org/a.git\n").is_err(),
        "a name is one plain folder name"
    );
}

#[test]
fn the_shipped_repo_list_parses_and_names_each_game_once() {
    let repos = parse_repos(include_str!("../downstream.txt")).unwrap();
    assert!(!repos.is_empty());
    let mut names: Vec<&str> = repos.iter().map(|r| r.name.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), repos.len());
}

#[test]
fn each_repo_is_cloned_into_its_own_folder_under_target_downstream() {
    let repo = Repo {
        name: "garland".into(),
        url: "u".into(),
        branch: "develop".into(),
    };
    assert_eq!(
        clone_dir(Path::new("/engine"), &repo),
        Path::new("/engine/target/downstream/garland")
    );
}

#[test]
fn a_game_names_the_engine_packages_it_takes_from_the_engine_git_url() {
    let manifest = format!(
        "[workspace.dependencies]\nlinterna = {{ git = \"{ENGINE_GIT}\", rev = \"abc\", default-features = false }}\n\
         serde = \"1\"\nother = {{ git = \"https://example.com/other.git\" }}\napp = {{ git = \"{ENGINE_GIT}\", rev = \"abc\" }}\n\
         fixed={{git=\"{ENGINE_GIT}\",rev=\"abc\"}}\n"
    );
    assert_eq!(engine_packages(&manifest), ["linterna", "app", "fixed"]);
    assert!(engine_packages("[package]\nname = \"x\"\n").is_empty());
}

#[test]
fn the_patch_points_every_named_engine_package_at_this_checkout() {
    let toml = patch_toml(
        Path::new("/src/engine"),
        &["linterna".to_string(), "app".to_string()],
    );
    assert_eq!(
        toml,
        format!(
            "[patch.\"{ENGINE_GIT}\"]\nlinterna = {{ path = \"/src/engine/crates/linterna\" }}\napp = {{ path = \"/src/engine/crates/app\" }}\n"
        )
    );
}
