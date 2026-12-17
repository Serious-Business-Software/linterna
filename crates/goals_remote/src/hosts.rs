//! The hosts file (rule 21): the owner's machines a tune or evaluation may use, and how the coordinator reaches one.

use serde::{Deserialize, Serialize};
use std::process::Command;

/// One host of a hosts file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Host {
    /// A name for warnings and errors.
    pub name: String,
    /// What `ssh` connects to, such as `user@host`.
    pub destination: String,
    /// The host's share of the work, and the threads its worker uses.
    pub jobs: u32,
    /// How long its shard may take before it counts as failed.
    pub timeout_seconds: u64,
    /// The checkout the worker runs in, at the coordinator's commit.
    pub dir: String,
    /// The command line before `goals worker`: `cargo run --release --locked -p app --bin linterna --` for the engine's
    /// games, a game's xtask for its own.
    pub command: String,
}

/// `hosts.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostsFile {
    pub hosts: Vec<Host>,
}

/// Builds the process that runs shell command `remote` on `host`.
pub type Launch = fn(&Host, &str) -> Command;

/// `ssh <destination> <remote>`, with no terminal and no password prompt.
pub fn ssh(host: &Host, remote: &str) -> Command {
    let mut c = Command::new("ssh");
    c.args(["-T", "-o", "BatchMode=yes", "--", &host.destination, remote]);
    c
}

/// `text` in single quotes for a POSIX shell, so a directory name is one word whatever it holds.
pub fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// A host's `dir` for its shell: quoted, with a leading `~/` left outside the quotes so the shell expands it.
pub fn shell_dir(dir: &str) -> String {
    match dir.strip_prefix("~/") {
        Some(rest) => format!("~/{}", shell_quote(rest)),
        None => shell_quote(dir),
    }
}
