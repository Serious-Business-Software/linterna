use app::cli::{Subcommands, Tool};
use app::pack_cmd::PackCommand;
use clap::Parser;
use game::content::{Limits, Pack};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

struct ScratchDir {
    path: PathBuf,
}

impl ScratchDir {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "linterna_pack_cli_{label}_{}_{nanos}_{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn write_sample_pack(dir: &Path) {
    std::fs::create_dir_all(dir.join("data")).unwrap();
    std::fs::create_dir_all(dir.join("levels")).unwrap();
    std::fs::write(
        dir.join("pack.json"),
        serde_json::json!({
            "format": 1,
            "id": "sample-pack",
            "version": "1.2.3",
            "game": "dodge",
            "title": "Sample Pack"
        })
        .to_string(),
    )
    .unwrap();
    // Include repetitive content so deflate compression shrinks the payload noticeably.
    let repetitive = "alpha beta gamma delta\n".repeat(128);
    std::fs::write(dir.join("levels/stage1.txt"), repetitive.as_bytes()).unwrap();
    std::fs::write(dir.join("data/tuning.json"), br#"{"speed":42}"#).unwrap();
}

fn run_linterna(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_linterna"))
        .args(args)
        .output()
        .unwrap()
}

fn parse_single_json_line(out: &Output) -> serde_json::Value {
    assert!(
        out.status.success(),
        "expected success, stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout.clone()).unwrap();
    assert_eq!(
        stdout.lines().count(),
        1,
        "expected exactly one JSON line on stdout, got: {stdout:?}"
    );
    serde_json::from_str(stdout.trim()).unwrap()
}

#[test]
fn clap_parses_pack_build_and_inspect() {
    let parsed =
        Tool::try_parse_from(["linterna", "pack", "build", "my-pack", "--out", "out.lpak"])
            .unwrap();
    match parsed.command {
        Subcommands::Pack(args) => match args.command {
            PackCommand::Build {
                dir,
                out,
                no_compress,
            } => {
                assert_eq!(dir, PathBuf::from("my-pack"));
                assert_eq!(out, PathBuf::from("out.lpak"));
                assert!(!no_compress);
            }
            PackCommand::Inspect { .. } => panic!("expected pack build"),
        },
        _ => panic!("expected Subcommands::Pack"),
    }

    let parsed_uncompressed = Tool::try_parse_from([
        "linterna",
        "pack",
        "build",
        "my-pack",
        "--out",
        "out.lpak",
        "--no-compress",
    ])
    .unwrap();
    match parsed_uncompressed.command {
        Subcommands::Pack(args) => match args.command {
            PackCommand::Build {
                dir,
                out,
                no_compress,
            } => {
                assert_eq!(dir, PathBuf::from("my-pack"));
                assert_eq!(out, PathBuf::from("out.lpak"));
                assert!(no_compress);
            }
            PackCommand::Inspect { .. } => panic!("expected pack build"),
        },
        _ => panic!("expected Subcommands::Pack"),
    }

    let parsed_inspect = Tool::try_parse_from(["linterna", "pack", "inspect", "out.lpak"]).unwrap();
    match parsed_inspect.command {
        Subcommands::Pack(args) => match args.command {
            PackCommand::Inspect { path } => assert_eq!(path, PathBuf::from("out.lpak")),
            PackCommand::Build { .. } => panic!("expected pack inspect"),
        },
        _ => panic!("expected Subcommands::Pack"),
    }
}

#[test]
fn build_and_inspect_roundtrip_compressed_and_uncompressed() {
    let scratch = ScratchDir::new("roundtrip");
    let pack_dir = scratch.path().join("sample-pack");
    write_sample_pack(&pack_dir);

    let expected = Pack::from_folder(&pack_dir, &Limits::default()).unwrap();
    let compressed_out = scratch.path().join("nested/dir/sample.lpak");
    let uncompressed_out = scratch.path().join("sample-raw.lpak");

    // 1. Compressed build (creates missing parent dirs)
    let out = run_linterna(&[
        "pack",
        "build",
        pack_dir.to_str().unwrap(),
        "--out",
        compressed_out.to_str().unwrap(),
    ]);
    let summary = parse_single_json_line(&out);
    let written_bytes = std::fs::read(&compressed_out).unwrap();
    let loaded = Pack::from_lpak(&written_bytes, &Limits::default()).unwrap();

    assert_eq!(summary["id"], "sample-pack");
    assert_eq!(summary["version"], "1.2.3");
    assert_eq!(summary["hash"], expected.hash().to_hex());
    assert_eq!(summary["files"], 2);
    assert_eq!(summary["bytes"], expected.bytes());
    assert_eq!(summary["lpak_bytes"], written_bytes.len() as u64);
    assert_eq!(summary["compressed"], true);
    assert_eq!(summary["path"], compressed_out.display().to_string());
    assert_eq!(loaded.hash(), expected.hash());
    assert_eq!(
        loaded.file("data/tuning.json"),
        expected.file("data/tuning.json")
    );
    assert_eq!(
        loaded.file("levels/stage1.txt"),
        expected.file("levels/stage1.txt")
    );

    // 2. Uncompressed build (--no-compress)
    let raw_out = run_linterna(&[
        "pack",
        "build",
        pack_dir.to_str().unwrap(),
        "--out",
        uncompressed_out.to_str().unwrap(),
        "--no-compress",
    ]);
    let raw_summary = parse_single_json_line(&raw_out);
    let raw_bytes = std::fs::read(&uncompressed_out).unwrap();
    let raw_loaded = Pack::from_lpak(&raw_bytes, &Limits::default()).unwrap();

    assert_eq!(raw_summary["id"], "sample-pack");
    assert_eq!(raw_summary["version"], "1.2.3");
    assert_eq!(raw_summary["hash"], expected.hash().to_hex());
    assert_eq!(raw_summary["files"], 2);
    assert_eq!(raw_summary["bytes"], expected.bytes());
    assert_eq!(raw_summary["lpak_bytes"], raw_bytes.len() as u64);
    assert_eq!(raw_summary["compressed"], false);
    assert_eq!(raw_loaded.hash(), expected.hash());
    assert!(
        written_bytes.len() < raw_bytes.len(),
        "compressed lpak ({}) should be smaller than uncompressed ({})",
        written_bytes.len(),
        raw_bytes.len()
    );

    // 3. Inspect both the .lpak file and the source folder
    let inspect_lpak = parse_single_json_line(&run_linterna(&[
        "pack",
        "inspect",
        compressed_out.to_str().unwrap(),
    ]));
    let inspect_dir = parse_single_json_line(&run_linterna(&[
        "pack",
        "inspect",
        pack_dir.to_str().unwrap(),
    ]));

    let expected_inspect = serde_json::json!({
        "id": "sample-pack",
        "version": "1.2.3",
        "hash": expected.hash().to_hex(),
        "files": 2,
        "bytes": expected.bytes(),
        "paths": ["data/tuning.json", "levels/stage1.txt"],
    });
    assert_eq!(inspect_lpak, expected_inspect);
    assert_eq!(inspect_dir, expected_inspect);

    // 4. Overwriting an existing .lpak leaves no temporary files behind
    let overwrite_summary = parse_single_json_line(&run_linterna(&[
        "pack",
        "build",
        pack_dir.to_str().unwrap(),
        "--out",
        compressed_out.to_str().unwrap(),
    ]));
    assert_eq!(overwrite_summary["hash"], expected.hash().to_hex());
    let entries: Vec<_> = std::fs::read_dir(compressed_out.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["sample.lpak"]);
}

#[test]
fn pack_errors_exit_nonzero_with_empty_stdout_and_stderr_message() {
    let scratch = ScratchDir::new("errors");

    // 1. Missing pack.json in folder
    let empty_dir = scratch.path().join("empty-pack");
    std::fs::create_dir_all(&empty_dir).unwrap();
    let out_file = scratch.path().join("should-not-exist.lpak");
    let missing_manifest = run_linterna(&[
        "pack",
        "build",
        empty_dir.to_str().unwrap(),
        "--out",
        out_file.to_str().unwrap(),
    ]);
    assert!(!missing_manifest.status.success());
    assert!(missing_manifest.stdout.is_empty());
    assert!(
        !String::from_utf8_lossy(&missing_manifest.stderr)
            .trim()
            .is_empty()
    );
    assert!(!out_file.exists());

    // 2. Corrupt / truncated .lpak file
    let corrupt_lpak = scratch.path().join("corrupt.lpak");
    std::fs::write(&corrupt_lpak, b"LPAK\x01\x00\x00").unwrap();
    let corrupt = run_linterna(&["pack", "inspect", corrupt_lpak.to_str().unwrap()]);
    assert!(!corrupt.status.success());
    assert!(corrupt.stdout.is_empty());
    let corrupt_err = String::from_utf8_lossy(&corrupt.stderr);
    assert!(!corrupt_err.trim().is_empty(), "expected error on stderr");

    // 3. Nonexistent path
    let missing_path = scratch.path().join("does-not-exist.lpak");
    let nonexistent = run_linterna(&["pack", "inspect", missing_path.to_str().unwrap()]);
    assert!(!nonexistent.status.success());
    assert!(nonexistent.stdout.is_empty());
    assert!(
        !String::from_utf8_lossy(&nonexistent.stderr)
            .trim()
            .is_empty()
    );

    // 4. Refusing to overwrite a directory with --out
    let valid_pack = scratch.path().join("valid-pack");
    write_sample_pack(&valid_pack);
    let existing_dir = scratch.path().join("existing-dir");
    std::fs::create_dir_all(&existing_dir).unwrap();
    let overwrite_dir = run_linterna(&[
        "pack",
        "build",
        valid_pack.to_str().unwrap(),
        "--out",
        existing_dir.to_str().unwrap(),
    ]);
    assert!(!overwrite_dir.status.success());
    assert!(overwrite_dir.stdout.is_empty());
    assert!(
        !String::from_utf8_lossy(&overwrite_dir.stderr)
            .trim()
            .is_empty()
    );
    assert!(existing_dir.is_dir());
}

#[test]
fn build_supports_bare_relative_out_and_long_filename_and_rejects_trailing_slash() {
    let pack_scratch = ScratchDir::new("edge_src");
    let pack_dir = pack_scratch.path().join("sample-pack");
    write_sample_pack(&pack_dir);
    let expected = Pack::from_folder(&pack_dir, &Limits::default()).unwrap();

    // 1. Bare relative --out out.lpak from current_dir
    let cwd_scratch = ScratchDir::new("bare_rel");
    let bare_out = Command::new(env!("CARGO_BIN_EXE_linterna"))
        .current_dir(cwd_scratch.path())
        .args([
            "pack",
            "build",
            pack_dir.to_str().unwrap(),
            "--out",
            "out.lpak",
        ])
        .output()
        .unwrap();
    let bare_summary = parse_single_json_line(&bare_out);
    assert_eq!(bare_summary["path"], "out.lpak");
    assert_eq!(bare_summary["hash"], expected.hash().to_hex());
    let bare_bytes = std::fs::read(cwd_scratch.path().join("out.lpak")).unwrap();
    let bare_loaded = Pack::from_lpak(&bare_bytes, &Limits::default()).unwrap();
    assert_eq!(bare_loaded.hash(), expected.hash());
    let cwd_entries: Vec<_> = std::fs::read_dir(cwd_scratch.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(cwd_entries, vec!["out.lpak"]);

    // 2. Trailing-slash --out newparent/trailing/ fails before creating parent or temp file
    let slash_scratch = ScratchDir::new("trailing_slash");
    let trailing_out = format!("{}/newparent/trailing/", slash_scratch.path().display());
    let trailing_res = run_linterna(&[
        "pack",
        "build",
        pack_dir.to_str().unwrap(),
        "--out",
        &trailing_out,
    ]);
    assert!(!trailing_res.status.success());
    assert!(trailing_res.stdout.is_empty());
    let trailing_err = String::from_utf8_lossy(&trailing_res.stderr);
    assert!(
        trailing_err.contains("not a file"),
        "expected 'not a file' error, got: {trailing_err}"
    );
    assert!(!slash_scratch.path().join("newparent").exists());
    assert_eq!(std::fs::read_dir(slash_scratch.path()).unwrap().count(), 0);

    // 3. Long (~230-byte) output filename succeeds without ENAMETOOLONG on temp file
    let long_scratch = ScratchDir::new("long_name");
    let long_name = format!("{}.lpak", "a".repeat(225));
    assert_eq!(long_name.len(), 230);
    let long_out = long_scratch.path().join(&long_name);
    let long_res = run_linterna(&[
        "pack",
        "build",
        pack_dir.to_str().unwrap(),
        "--out",
        long_out.to_str().unwrap(),
    ]);
    let long_summary = parse_single_json_line(&long_res);
    assert_eq!(long_summary["hash"], expected.hash().to_hex());
    let long_loaded =
        Pack::from_lpak(&std::fs::read(&long_out).unwrap(), &Limits::default()).unwrap();
    assert_eq!(long_loaded.hash(), expected.hash());
    let long_entries: Vec<_> = std::fs::read_dir(long_scratch.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(long_entries, vec![long_name]);
}

#[test]
fn inspect_rejects_oversized_lpak_file() {
    let scratch = ScratchDir::new("oversized");
    let big = scratch.path().join("huge.lpak");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(600 * 1024 * 1024)
        .unwrap();
    let res = run_linterna(&["pack", "inspect", big.to_str().unwrap()]);
    assert!(!res.status.success());
    assert!(res.stdout.is_empty());
    let err = String::from_utf8_lossy(&res.stderr);
    assert!(
        err.contains("larger than"),
        "expected size-limit error on stderr, got: {err}"
    );
}
