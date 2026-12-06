mod support;

use std::ffi::OsString;
use std::process::Command;
use support::TempRepo;
use xtask::gate::env::scrub_from;

const GIT: [&str; 12] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_CONFIG",
    "GIT_CONFIG_GLOBAL",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_KEY_0",
    "GIT_CEILING_DIRECTORIES",
    "GIT_EXEC_PATH",
];

#[test]
fn scrub_removes_every_git_variable_and_keeps_the_rest() {
    let keep = ["PATH", "HOME", "CARGO_HOME", "GITHUB_TOKEN", "MY_GIT_DIR"];
    let mut cmd = Command::new("cargo");
    let names = GIT.iter().chain(keep.iter()).map(OsString::from);
    scrub_from(&mut cmd, names);
    let removed: Vec<String> = cmd
        .get_envs()
        .filter(|(_, v)| v.is_none())
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
    for name in GIT {
        assert!(removed.iter().any(|r| r == name), "{name}: {removed:?}");
    }
    for name in keep {
        assert!(!removed.iter().any(|r| r == name), "{name}: {removed:?}");
    }
}

#[test]
fn a_scrubbed_child_does_not_see_git_dir_set_on_the_command() {
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "echo \"${GIT_DIR-unset} ${GIT_WORK_TREE-unset}\""]);
    cmd.env("GIT_DIR", "/nonexistent/.git")
        .env("GIT_WORK_TREE", "/nonexistent");
    let names = ["GIT_DIR", "GIT_WORK_TREE"].map(OsString::from);
    scrub_from(&mut cmd, names.into_iter());
    let out = cmd.output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "unset unset");
}

#[test]
fn the_gate_itself_ignores_a_leaked_git_dir() {
    let here = TempRepo::new();
    here.commit(&[("README.md", "here\n")]);
    let other = TempRepo::new();
    other.commit(&[("README.md", "other\n")]);
    let status = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .current_dir(&here.path)
        .env("GIT_DIR", other.path.join(".git"))
        .env("GIT_WORK_TREE", &other.path)
        .env("GIT_INDEX_FILE", other.path.join(".git/index"))
        .args(["gate", "--parent", "no-such-ref"])
        .status()
        .unwrap();
    assert!(!status.success());
    assert!(
        here.path.join("target/gate").is_dir(),
        "the report belongs to the repository the gate was started in"
    );
    assert!(
        !other.path.join("target").exists(),
        "the leaked GIT_DIR's repository was used"
    );
}
