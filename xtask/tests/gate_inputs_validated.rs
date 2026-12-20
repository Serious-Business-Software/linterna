//! Hostile values from a candidate's Cargo.lock or the downstream list never reach a shell or a git option.

use xtask::downstream::{check_git_arg, parse_repos};
use xtask::gate::env::reap_allowed;
use xtask::gate::remote::checked_bindgen_version;

#[test]
fn a_hostile_bindgen_version_is_refused() {
    for bad in [
        "0.2.1; touch x",
        "0.2",
        "0.2.1.4",
        "a.b.c",
        "0.2.-1",
        "0.2.1\n",
        "$(id)",
        " 0.2.1",
        "0..1",
    ] {
        assert!(checked_bindgen_version(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_plain_bindgen_version_passes_and_empty_means_the_default() {
    assert_eq!(checked_bindgen_version("0.2.130").unwrap(), "0.2.130");
    assert_eq!(checked_bindgen_version("").unwrap(), "");
}

#[test]
fn reaping_refuses_root_and_the_current_user() {
    assert!(reap_allowed(0, Some(501)).is_err());
    assert!(reap_allowed(501, Some(501)).is_err());
    assert!(reap_allowed(1000, None).is_err());
    assert!(reap_allowed(1000, Some(0)).is_ok());
}

#[test]
fn git_arguments_that_look_like_options_are_refused() {
    assert!(check_git_arg("--upload-pack=touch x", "url").is_err());
    assert!(check_git_arg("-b", "branch").is_err());
    assert!(check_git_arg("main\nx", "branch").is_err());
    assert!(check_git_arg("git@github.com:Org/a.git", "url").is_ok());
    assert!(parse_repos("a --upload-pack=x:y\n").is_err());
    assert!(parse_repos("a git@h:o/a.git -main\n").is_err());
    assert!(parse_repos("a git@h:o/a.git main\n").is_ok());
}
