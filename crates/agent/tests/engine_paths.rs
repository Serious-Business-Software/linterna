use agent::{
    AgentError, Command, Engine, ErrorCode, NoProgress, Registry, Response, StepInputs, entry,
};
use std::path::{Path, PathBuf};

fn registry() -> Registry {
    Registry {
        entries: vec![entry::<pong::Pong>(
            include_str!("../../pong/pong.json"),
            "Pong",
        )],
    }
}

fn run(e: &mut Engine, cmd: Command) -> Result<Response, AgentError> {
    e.execute(cmd, &NoProgress)
}

/// A scratch directory that is removed with everything in it when dropped, even if the test panics.
struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new(name: &str) -> ScratchDir {
        let dir =
            std::env::temp_dir().join(format!("linterna-paths-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        ScratchDir(dir.canonicalize().unwrap())
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// An engine rooted at `root` with one bots-only Pong session `s1` stepped 30 ticks.
fn rooted(root: &Path) -> Engine {
    let mut e = Engine::with_root(registry(), root).unwrap();
    let open = Command::Open {
        game: "pong".into(),
        seed: 1,
        config: None,
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
    };
    run(&mut e, open).unwrap();
    let step = Command::Step {
        session: "s1".into(),
        ticks: 30,
        inputs: StepInputs::default(),
    };
    run(&mut e, step).unwrap();
    e
}

fn save(e: &mut Engine, path: impl Into<PathBuf>) -> Result<Response, AgentError> {
    let cmd = Command::Save {
        session: "s1".into(),
        path: path.into(),
    };
    run(e, cmd)
}

fn assert_path_error(err: &AgentError, root: &Path) {
    assert_eq!(err.code, ErrorCode::Path, "{err}");
    let root = root.display().to_string();
    assert!(err.message.contains(&root), "{err}");
    assert!(err.valid.contains(&root), "{err}");
}

#[test]
fn a_relative_save_lands_in_the_root_and_loads_back() {
    let root = ScratchDir::new("relative");
    std::fs::create_dir(root.0.join("sub")).unwrap();
    let mut e = rooted(&root.0);
    let Response::Saved { path, ticks } = save(&mut e, "sub/../a.json").unwrap() else {
        panic!("expected Saved");
    };
    assert_eq!(path, root.0.join("a.json"));
    assert_eq!(ticks, 30);
    let load = Command::Load {
        path: "a.json".into(),
        tick: None,
    };
    let Response::Opened { tick, .. } = run(&mut e, load).unwrap() else {
        panic!("expected Opened");
    };
    assert_eq!(tick, 30);
    let verify = Command::Verify {
        path: root.0.join("a.json"),
    };
    let Response::Verified { ok, .. } = run(&mut e, verify).unwrap() else {
        panic!("expected Verified");
    };
    assert!(ok);
}

#[test]
fn paths_outside_the_root_are_refused() {
    let root = ScratchDir::new("inside");
    let outside = ScratchDir::new("outside");
    let mut e = rooted(&root.0);
    let escapes = [
        PathBuf::from("../escape.json"),
        PathBuf::from("missing/../../escape.json"),
        outside.0.join("abs.json"),
    ];
    for path in escapes {
        let err = save(&mut e, path.clone()).unwrap_err();
        assert_path_error(&err, &root.0);
        let err = run(&mut e, Command::Verify { path: path.clone() }).unwrap_err();
        assert_path_error(&err, &root.0);
        let load = Command::Load { path, tick: None };
        assert_path_error(&run(&mut e, load).unwrap_err(), &root.0);
    }
    assert_eq!(std::fs::read_dir(&outside.0).unwrap().count(), 0);
}

#[test]
fn a_symlink_out_of_the_root_is_refused() {
    let root = ScratchDir::new("link-root");
    let outside = ScratchDir::new("link-target");
    std::os::unix::fs::symlink(&outside.0, root.0.join("out")).unwrap();
    std::fs::write(outside.0.join("secret.json"), "{}").unwrap();
    std::os::unix::fs::symlink(outside.0.join("secret.json"), root.0.join("file.json")).unwrap();
    let mut e = rooted(&root.0);
    assert_path_error(&save(&mut e, "out/x.json").unwrap_err(), &root.0);
    let verify = Command::Verify {
        path: "file.json".into(),
    };
    assert_path_error(&run(&mut e, verify).unwrap_err(), &root.0);
    assert!(!outside.0.join("x.json").exists());
}

#[test]
fn save_writes_only_json_and_never_clobbers_other_files() {
    let root = ScratchDir::new("clobber");
    let mut e = rooted(&root.0);
    let err = save(&mut e, "a.txt").unwrap_err();
    assert_eq!(err.code, ErrorCode::Path, "{err}");
    assert!(!root.0.join("a.txt").exists());
    std::fs::write(root.0.join("notes.json"), "my notes").unwrap();
    let err = save(&mut e, "notes.json").unwrap_err();
    assert_eq!(err.code, ErrorCode::Path, "{err}");
    assert_eq!(
        std::fs::read_to_string(root.0.join("notes.json")).unwrap(),
        "my notes"
    );
    save(&mut e, "r.json").unwrap();
    save(&mut e, "r.json").unwrap();
    let names: Vec<_> = std::fs::read_dir(&root.0)
        .unwrap()
        .map(|f| f.unwrap().file_name())
        .collect();
    assert_eq!(
        names.len(),
        2,
        "no temporary file is left behind: {names:?}"
    );
}

#[test]
fn parse_errors_name_the_place_but_not_the_contents() {
    let root = ScratchDir::new("parse");
    let mut e = rooted(&root.0);
    std::fs::write(
        root.0.join("bad.json"),
        "{\"game\": \"pong\",\n \"seed\": \"TOP-SECRET\"}",
    )
    .unwrap();
    let verify = Command::Verify {
        path: "bad.json".into(),
    };
    let load = Command::Load {
        path: "bad.json".into(),
        tick: None,
    };
    for cmd in [verify, load] {
        let err = run(&mut e, cmd).unwrap_err();
        assert_eq!(err.code, ErrorCode::Replay, "{err}");
        assert!(!err.to_string().contains("TOP-SECRET"), "{err}");
        assert!(err.message.contains("bad.json"), "{err}");
        assert!(err.message.contains("line 2"), "{err}");
    }
}

#[test]
fn capture_outside_the_root_is_refused_before_rendering() {
    let root = ScratchDir::new("capture");
    let outside = ScratchDir::new("capture-out");
    let mut e = rooted(&root.0);
    let cmd = Command::Capture {
        session: "s1".into(),
        dir: Some(outside.0.clone()),
        size: [64, 36],
    };
    assert_path_error(&run(&mut e, cmd).unwrap_err(), &root.0);
    assert!(!e.has_gpu());
}

#[test]
fn a_missing_root_is_refused() {
    let err = Engine::with_root(registry(), Path::new("/no/such/linterna/root"))
        .err()
        .unwrap();
    assert_eq!(err.code, ErrorCode::Path, "{err}");
}
