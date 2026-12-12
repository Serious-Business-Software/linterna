//! QW-2c: `cargo xtask clip` runs the game's own binary with `LINTERNA_CLIP` set to the request as JSON.

use std::path::Path;
use xtask::clip::{ENV, Spec, command, parse_size, request};

const SPEC: Spec = Spec {
    from: 10,
    to: 70,
    every: 2,
    size: [640, 360],
};

#[test]
fn sizes_read_width_by_height() {
    assert_eq!(parse_size("640x360").unwrap(), [640, 360]);
    assert!(parse_size("640").is_err());
    assert!(parse_size("ax3").is_err());
}

#[test]
fn outputs_default_under_dist_clips() {
    let root = Path::new("/repo");
    let gif = request(root, Path::new("runs/boss.json"), SPEC, None, false);
    assert_eq!(gif.replay, Path::new("/repo/runs/boss.json"));
    assert_eq!(gif.out, Path::new("/repo/dist/clips/boss.gif"));
    let png = request(root, Path::new("/abs/boss.json"), SPEC, None, true);
    assert_eq!(png.replay, Path::new("/abs/boss.json"));
    assert_eq!(png.out, Path::new("/repo/dist/clips/boss"));
    let named = request(
        root,
        Path::new("boss.json"),
        SPEC,
        Some(Path::new("out/a.gif")),
        false,
    );
    assert_eq!(named.out, Path::new("/repo/out/a.gif"));
}

#[test]
fn the_command_runs_the_game_with_the_request() {
    let root = Path::new("/repo");
    let req = request(root, Path::new("boss.json"), SPEC, None, false);
    let cmd = command(root, "wickwood", &req).unwrap();
    let args: Vec<_> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        args,
        ["run", "--locked", "-p", "wickwood", "--bin", "wickwood"]
    );
    let env = cmd
        .get_envs()
        .find(|(k, _)| *k == ENV)
        .and_then(|(_, v)| v)
        .expect("the clip variable");
    let json: serde_json::Value = serde_json::from_str(&env.to_string_lossy()).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "replay": "/repo/boss.json",
            "spec": { "from": 10, "to": 70, "every": 2, "size": [640, 360] },
            "out": "/repo/dist/clips/boss.gif",
            "png": false,
        })
    );
    assert_eq!(ENV, "LINTERNA_CLIP");
}
