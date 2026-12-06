use std::ffi::OsString;
use std::process::Command;
use xtask::gate::env::{child_identity, scrub_as, scrub_from};

#[test]
fn the_child_identity_needs_both_ids_and_never_root() {
    assert_eq!(child_identity(None, None), Ok(None));
    assert_eq!(
        child_identity(Some("1000"), Some("1001")),
        Ok(Some((1000, 1001)))
    );
    for (u, g) in [
        (Some("1000"), None),
        (None, Some("1000")),
        (Some("x"), Some("1000")),
        (Some("0"), Some("1000")),
        (Some("1000"), Some("0")),
        (Some(""), Some("")),
    ] {
        assert!(child_identity(u, g).is_err(), "{u:?} {g:?} was accepted");
    }
}

#[test]
fn children_never_see_the_identity_variables() {
    let mut cmd = Command::new("true");
    let vars = ["ENGINE_GATE_CHILD_UID", "ENGINE_GATE_CHILD_GID", "PATH"];
    scrub_from(&mut cmd, vars.iter().map(OsString::from));
    let removed: Vec<String> = cmd
        .get_envs()
        .filter(|(_, v)| v.is_none())
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
    assert!(
        removed.contains(&"ENGINE_GATE_CHILD_UID".to_string()),
        "{removed:?}"
    );
    assert!(
        removed.contains(&"ENGINE_GATE_CHILD_GID".to_string()),
        "{removed:?}"
    );
    assert!(!removed.contains(&"PATH".to_string()), "{removed:?}");
}

#[test]
fn a_configured_identity_reaches_every_child() {
    let id = |flag: &str| {
        let out = Command::new("id").arg(flag).output().unwrap();
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse::<u32>()
            .unwrap()
    };
    let (uid, gid) = (id("-u"), id("-g"));
    if uid == 0 {
        return; // As root any uid works; the check below needs an unprivileged runner.
    }
    let mut cmd = Command::new("sh");
    scrub_as(&mut cmd, std::iter::empty(), Some((uid, gid)));
    let out = cmd.args(["-c", "id -u; id -g"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(text, format!("{uid}\n{gid}\n"));
    assert_ne!(text.lines().next(), Some("0"));
    let mut cmd = Command::new("sh");
    scrub_as(&mut cmd, std::iter::empty(), Some((uid + 1, gid)));
    let out = cmd.args(["-c", "id -u"]).output();
    assert!(out.is_err(), "the identity was not applied: {out:?}");
}
