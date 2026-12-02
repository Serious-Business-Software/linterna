mod support;

use support::TempRepo;
use xtask::gate::remote::{Mode, mode, mode_note, parse_config};
use xtask::protected_violations;

const MODAL: &str = "# Where `cargo xtask gate` runs.\n\nENGINE_GATE_REMOTE = \"modal\"\n";

#[test]
fn the_config_selects_modal_or_local() {
    assert_eq!(parse_config(MODAL), Ok(true));
    assert_eq!(parse_config("ENGINE_GATE_REMOTE = \"local\"\n"), Ok(false));
    assert_eq!(parse_config("# nothing set\n\n"), Ok(false));
    assert_eq!(parse_config("ENGINE_GATE_REMOTE=\"modal\""), Ok(true));
}

#[test]
fn a_malformed_or_unknown_config_is_an_error() {
    for text in [
        "ENGINE_GATE_REMOTE = \"aws\"\n",
        "ENGINE_GATE_REMOTE = modal\n",
        "OTHER = \"modal\"\n",
        "ENGINE_GATE_REMOTE\n",
        "ENGINE_GATE_REMOTE = \"modal\"\nENGINE_GATE_REMOTE = \"local\"\n",
    ] {
        assert!(parse_config(text).is_err(), "{text:?} was accepted");
    }
}

#[test]
fn flags_and_config_pick_the_mode() {
    assert_eq!(mode(false, false, None), Ok(Mode::Local { forced: false }));
    assert_eq!(mode(false, false, Some(MODAL)), Ok(Mode::Remote));
    assert_eq!(mode(true, false, None), Ok(Mode::Remote));
    assert_eq!(
        mode(false, true, Some(MODAL)),
        Ok(Mode::Local { forced: true })
    );
    assert!(mode(true, true, None).is_err());
    assert!(mode(false, true, Some("ENGINE_GATE_REMOTE = 1\n")).is_err());
}

#[test]
fn the_mode_is_recorded_in_words() {
    assert!(mode_note(Mode::Local { forced: true }).contains("forced by --local"));
    assert!(mode_note(Mode::Local { forced: false }).starts_with("mode: local"));
    assert!(mode_note(Mode::Remote).starts_with("mode: remote"));
}

#[test]
fn the_gate_config_is_a_protected_file() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("README.md", "x\n")]);
    let candidate = repo.commit(&[("xtask/gate.toml", MODAL)]);
    let v = protected_violations(&repo.path, &parent, &candidate).unwrap();
    assert!(
        v.iter()
            .any(|m| m.contains("xtask/gate.toml: protected path changed")),
        "{v:?}"
    );
    let edited = repo.commit(&[("xtask/gate.toml", "ENGINE_GATE_REMOTE = \"local\"\n")]);
    let v = protected_violations(&repo.path, &candidate, &edited).unwrap();
    assert!(
        v.iter().any(|m| m.contains("protected path changed")),
        "{v:?}"
    );
}
