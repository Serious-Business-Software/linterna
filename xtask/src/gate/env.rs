//! The environment cargo runs in: no override files in ancestor directories, no override variables.

use super::git::git_bytes;
use anyhow::{Result, bail};
use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const SCRUBBED: [&str; 8] = [
    "RUSTFLAGS",
    "RUSTDOCFLAGS",
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTC",
    "RUSTDOC",
    "RUSTUP_TOOLCHAIN",
    "RUSTC_BOOTSTRAP",
];
const OVERRIDES: [&str; 4] = [
    ".cargo/config",
    ".cargo/config.toml",
    "rust-toolchain",
    "rust-toolchain.toml",
];

/// Removes every `CARGO_*` and `__CARGO*` variable except `CARGO_HOME`, every `GIT_*` variable, `PROPTEST_*` and the
/// compiler selectors in `SCRUBBED`.
pub fn scrub_from(cmd: &mut Command, vars: impl Iterator<Item = OsString>) {
    for name in vars {
        let s = name.to_string_lossy();
        let cargo = (s.starts_with("CARGO_") && s != "CARGO_HOME") || s.starts_with("__CARGO");
        // `GIT_*` (GIT_DIR, GIT_WORK_TREE, GIT_INDEX_FILE, GIT_CONFIG*, ..) would point a test's temporary
        // repository, or any git a child runs, at the real one.
        let git = s.starts_with("GIT_");
        let identity = s.starts_with("ENGINE_GATE_CHILD_") || s.starts_with("ENGINE_GATE_HELD_");
        if cargo || git || identity || s.starts_with("PROPTEST_") || SCRUBBED.contains(&&*s) {
            cmd.env_remove(&name);
        }
    }
}

/// `scrub_from` the current process environment. Set `CARGO_TARGET_DIR` after calling it, not before.
pub fn scrub(cmd: &mut Command) {
    // `gate::run` refuses a malformed identity before any child starts, so only a valid one reaches here.
    let identity = child_identity_from_env().ok().flatten();
    scrub_as(cmd, std::env::vars_os().map(|(k, _)| k), identity);
    // Tests never open real audio or gamepad devices: a verdict must not depend on the gate machine's hardware.
    cmd.env("LINTERNA_NO_DEVICES", "1");
    // Every gate build starts from a fresh checkout, so incremental state is written and never read, and full debug
    // info makes each test executable several hundred megabytes. Line tables keep file and line in panics and
    // backtraces; neither setting changes what a test does.
    cmd.env("CARGO_INCREMENTAL", "0");
    cmd.env("CARGO_PROFILE_DEV_DEBUG", "line-tables-only");
    if let Some(home) = child_home(identity, std::env::var_os("ENGINE_GATE_CHILD_HOME")) {
        cmd.env("HOME", home);
    }
}

/// The `HOME` children get (`ENGINE_GATE_CHILD_HOME`, remote only): the judge's own `HOME` is root's and holds its
/// lock file, so the unprivileged children get a home they can write. Only with a child identity.
pub fn child_home(identity: Option<(u32, u32)>, home: Option<OsString>) -> Option<OsString> {
    identity.and(home)
}

/// `scrub_from`, then the child identity: every child the gate starts goes through here, so with an identity set
/// none of them (cargo, tests, git, `sh` for file copies, the candidate's binaries) runs as the gate's own user.
pub fn scrub_as(
    cmd: &mut Command,
    vars: impl Iterator<Item = OsString>,
    identity: Option<(u32, u32)>,
) {
    scrub_from(cmd, vars);
    if let Some((uid, gid)) = identity {
        cmd.uid(uid).gid(gid);
    }
}

/// The unprivileged user and group every scrubbed child (cargo, tests, git, the candidate's binaries) runs as, from
/// `ENGINE_GATE_CHILD_UID` and `ENGINE_GATE_CHILD_GID`. The remote container sets both, so candidate code can never
/// write where the gate (root) keeps its result. Both or neither; root (0) and anything but a number are errors.
pub fn child_identity(uid: Option<&str>, gid: Option<&str>) -> Result<Option<(u32, u32)>, String> {
    let id = |v: &str| v.parse::<u32>().ok().filter(|&n| n != 0);
    match (uid, gid) {
        (None, None) => Ok(None),
        (Some(u), Some(g)) => match (id(u), id(g)) {
            (Some(u), Some(g)) => Ok(Some((u, g))),
            _ => Err(format!(
                "ENGINE_GATE_CHILD_UID/GID must be non-zero numbers, got {u:?}/{g:?}"
            )),
        },
        _ => Err("ENGINE_GATE_CHILD_UID and ENGINE_GATE_CHILD_GID must be set together".into()),
    }
}

/// With a child identity set (the remote container only), SIGKILLs every process of that user, so nothing a
/// candidate started survives into the next step of the judge. Without one it does nothing: on this machine the
/// children run as the person's own user, and `kill -1` there would take their terminal with it.
pub fn reap_children() {
    let ids = [child_identity_from_env(), held_identity_from_env()];
    let me = Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|t| t.trim().parse::<u32>().ok());
    for (uid, gid) in ids.into_iter().filter_map(|i| i.ok().flatten()) {
        if let Err(why) = reap_allowed(uid, me) {
            eprintln!("not reaping: {why}");
            continue;
        }
        let mut cmd = Command::new("sh");
        scrub(&mut cmd);
        let _ = cmd.uid(uid).gid(gid).args(["-c", "kill -9 -1"]).output();
    }
}

/// Whether `kill -9 -1` may run as `uid`: never as root and never as the current user (`me`; unknown fails closed),
/// since it would kill the person's own session.
pub fn reap_allowed(uid: u32, me: Option<u32>) -> Result<(), String> {
    match me {
        _ if uid == 0 => Err("the child uid is 0 (root)".into()),
        None => Err("the current uid is unknown".into()),
        Some(m) if m == uid => Err(format!("the child uid {uid} is the current user's own uid")),
        Some(_) => Ok(()),
    }
}

/// `reap_children`, then confirms on Linux (`/proc`) that no process of either unprivileged user is left, retrying
/// briefly; false if one survives. Without an identity it is trivially true.
pub fn reap_and_confirm() -> bool {
    let uids: Vec<u32> = [child_identity_from_env(), held_identity_from_env()]
        .into_iter()
        .filter_map(|i| i.ok().flatten().map(|(u, _)| u))
        .collect();
    if uids.is_empty() {
        return true;
    }
    for _ in 0..50 {
        reap_children();
        let Ok(procs) = std::fs::read_dir("/proc") else {
            return false; // No way to confirm: fail closed.
        };
        let alive = procs.flatten().any(|e| {
            let pid = e
                .file_name()
                .to_string_lossy()
                .bytes()
                .all(|b| b.is_ascii_digit());
            match std::fs::read_to_string(e.path().join("status")) {
                _ if !pid => false,
                Ok(text) => status_alive(Some(&text), &uids),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => false,
                Err(_) => status_alive(None, &uids),
            }
        });
        if !alive {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

/// Whether a `/proc/<pid>/status` belongs to one of `uids`: any of the `Uid:` line's real, effective, saved and
/// filesystem ids (the directory's owner turns to root for a non-dumpable process, so it is not used). An unreadable
/// status (`None`), a missing `Uid:` line or a malformed one counts as alive: the barrier fails closed.
pub fn status_alive(status: Option<&str>, uids: &[u32]) -> bool {
    let Some(line) = status.and_then(|s| s.lines().find(|l| l.starts_with("Uid:"))) else {
        return true;
    };
    let ids: Vec<Option<u32>> = line["Uid:".len()..]
        .split_whitespace()
        .map(|f| f.parse().ok())
        .collect();
    if ids.len() != 4 || ids.iter().any(Option::is_none) {
        return true;
    }
    ids.into_iter().flatten().any(|id| uids.contains(&id))
}

/// After the held-out runs (remote only): every `/tmp` and `/dev/shm` entry owned by either unprivileged user is
/// removed (symlinks themselves, never their targets), so nothing a held-out run left can reach a later process.
pub fn wipe_shared_tmp() {
    use std::os::unix::fs::MetadataExt;
    let uids: Vec<u32> = [child_identity_from_env(), held_identity_from_env()]
        .into_iter()
        .filter_map(|i| i.ok().flatten().map(|(u, _)| u))
        .collect();
    for dir in [Path::new("/tmp"), Path::new("/dev/shm")]
        .iter()
        .filter(|_| !uids.is_empty())
    {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if uids.contains(&meta.uid()) {
                let _ = match meta.is_dir() {
                    true => std::fs::remove_dir_all(entry.path()),
                    false => std::fs::remove_file(entry.path()),
                };
            }
        }
    }
}

/// The user and group only the held-out determinism runs use, from `ENGINE_GATE_HELD_UID` and `_GID` (the remote
/// container sets them; the held-out directory belongs to that user alone). No other child can read held-out
/// scenarios, so no output the gate keeps from them can quote one.
pub fn held_identity_from_env() -> Result<Option<(u32, u32)>, String> {
    let var = |k: &str| std::env::var(k).ok();
    let (u, g) = (var("ENGINE_GATE_HELD_UID"), var("ENGINE_GATE_HELD_GID"));
    child_identity(u.as_deref(), g.as_deref())
}

/// `child_identity` from this process's environment.
pub fn child_identity_from_env() -> Result<Option<(u32, u32)>, String> {
    let var = |k: &str| std::env::var(k).ok();
    let (u, g) = (var("ENGINE_GATE_CHILD_UID"), var("ENGINE_GATE_CHILD_GID"));
    child_identity(u.as_deref(), g.as_deref())
}

/// Fails if cargo, run in `<main_root>/.worktrees/*`, would read a config or toolchain override from an ancestor
/// directory. Exempt: `<cargo_home>/config.toml` (its SHA-256 is returned for the report) and the main checkout's own
/// files when they equal the blob in `parent` (the gate's parent commit).
pub fn check_environment(main_root: &Path, cargo_home: &Path, parent: &str) -> Result<String> {
    let start = main_root.join(".worktrees");
    let start = start.canonicalize().unwrap_or(start);
    let main = main_root.canonicalize().unwrap_or(main_root.to_path_buf());
    let home_config = cargo_home.join("config.toml");
    let home_config = home_config.canonicalize().unwrap_or(home_config);
    let mut bad: Vec<PathBuf> = Vec::new();
    for dir in start.ancestors() {
        for rel in OVERRIDES {
            let file = dir.join(rel);
            let blob = git_bytes(&main, &["show", &format!("{parent}:{rel}")]).ok();
            let own = dir == main && blob.is_some() && blob == std::fs::read(&file).ok();
            if file.symlink_metadata().is_ok() && file != home_config && !own {
                bad.push(file);
            }
        }
    }
    if !bad.is_empty() {
        bail!("cargo would read override files outside the checkouts: {bad:?}; remove them");
    }
    let out = Command::new("shasum")
        .args(["-a", "256"])
        .arg(&home_config)
        .output();
    let text = out.ok().filter(|o| o.status.success());
    let text = text.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let sum = text.as_deref().and_then(|t| t.split_whitespace().next());
    Ok(format!(
        "no override files above the worktrees; CARGO_HOME config sha256 {}",
        sum.unwrap_or("unreadable")
    ))
}
