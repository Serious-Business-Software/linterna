//! DG-13b1: the hosts file and how a host is reached (contract rule 21).

use goals_remote::hosts::{Host, HostsFile, shell_dir, shell_quote, ssh};
use serde_json::json;

#[test]
fn a_hosts_file_reads_as_json_and_refuses_unknown_fields() {
    let hosts: HostsFile = serde_json::from_value(json!({ "hosts": [
        { "name": "imac", "destination": "user@builder.local", "jobs": 14, "timeout_seconds": 600, "dir": "~/code/game",
          "command": "cargo run --release --locked -p app --bin linterna --" }
    ]}))
    .unwrap();
    assert_eq!(
        (hosts.hosts[0].name.as_str(), hosts.hosts[0].jobs),
        ("imac", 14)
    );
    let extra = json!({ "hosts": [{ "name": "a", "destination": "a", "jobs": 1, "timeout_seconds": 1, "dir": "d", "command": "c", "port": 22 }] });
    assert!(serde_json::from_value::<HostsFile>(extra).is_err());
}

#[test]
fn ssh_runs_one_remote_command_without_prompts() {
    let host = Host {
        name: "h".into(),
        destination: "user@box".into(),
        jobs: 2,
        timeout_seconds: 60,
        dir: "/srv/x".into(),
        command: "linterna".into(),
    };
    let c = ssh(&host, "git -C '/srv/x' rev-parse HEAD");
    assert_eq!(c.get_program(), "ssh");
    let args: Vec<_> = c
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        args,
        [
            "-T",
            "-o",
            "BatchMode=yes",
            "--",
            "user@box",
            "git -C '/srv/x' rev-parse HEAD"
        ]
    );
}

#[test]
fn directories_are_one_shell_word() {
    assert_eq!(shell_quote("a b"), "'a b'");
    assert_eq!(shell_quote("it's"), r"'it'\''s'");
    assert_eq!(shell_dir("~/code/my game"), "~/'code/my game'");
    assert_eq!(shell_dir("/srv/$(x)"), "'/srv/$(x)'");
}
