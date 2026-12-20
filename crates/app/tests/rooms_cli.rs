use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use world::rooms::{PREVIEW_START, Recipe, TemplateSet, generate};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../world/tests/data/rooms")
}

/// A fresh scratch folder for one call.
fn scratch() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("rooms_cli_{}_{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn rooms(args: &[&str], recipe: &Path) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_linterna"));
    cmd.arg("rooms")
        .arg(args[0])
        .arg("--templates")
        .arg(fixtures())
        .arg("--recipe")
        .arg(recipe);
    cmd.args(&args[1..]).output().unwrap()
}

fn json(out: &Output) -> serde_json::Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn generate_prints_the_librarys_summary_and_writes_a_preview() {
    let recipe = fixtures().join("crypt.recipe.json");
    let dir = scratch();
    let png = dir.join("level.png");
    let summary = json(&rooms(
        &[
            "generate",
            "--seed",
            "11",
            "--png",
            png.to_str().unwrap(),
            "--scale",
            "3",
        ],
        &recipe,
    ));
    let set = TemplateSet::load_dir(&fixtures()).unwrap();
    let parsed = Recipe::from_json(&std::fs::read_to_string(&recipe).unwrap()).unwrap();
    let level = generate(&set, &parsed, 11).unwrap();
    assert_eq!(summary, level.summary());
    assert_eq!(summary["digest"], level.digest().to_hex());

    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&png).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!([info.width, info.height], level.bounds.size.map(|s| s * 3));
    let start = level.start.unwrap();
    let (x, y) = (
        (start.x - level.bounds.min.x) as u32 * 3 + 1,
        (start.y - level.bounds.min.y) as u32 * 3 + 1,
    );
    let i = ((y * info.width + x) * 4) as usize;
    assert_eq!(pixels[i..i + 3], PREVIEW_START);

    let file = dir.join("summary.json");
    let out = rooms(
        &["generate", "--seed", "11", "--json", file.to_str().unwrap()],
        &recipe,
    );
    assert!(out.status.success() && out.stdout.is_empty());
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(written, summary);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_invalid_recipe_exits_1_with_the_error() {
    let dir = scratch();
    let bad = dir.join("bad.json");
    std::fs::write(
        &bad,
        r#"{"version": 2, "name": "x", "movement": {"mode": "none"}, "main": []}"#,
    )
    .unwrap();
    let out = rooms(&["generate", "--seed", "0"], &bad);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("version"), "{err}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn sweep_and_bench_print_their_reports() {
    let recipe = fixtures().join("crypt.recipe.json");
    let report = json(&rooms(&["sweep", "--seeds", "0..20"], &recipe));
    assert_eq!(
        (report["seeds"].as_u64(), report["ok"].as_u64()),
        (Some(20), Some(20))
    );
    assert_eq!(report["failed"], serde_json::json!([]));
    let bench = json(&rooms(&["bench", "--seeds", "0..5"], &recipe));
    assert_eq!(bench["seeds"], 5);
    for key in [
        "min_us",
        "median_us",
        "p95_us",
        "max_us",
        "attempts",
        "rooms",
        "failed",
    ] {
        assert!(bench[key].is_u64(), "{key}: {bench}");
    }
    assert!(bench["min_us"].as_u64() <= bench["max_us"].as_u64());
    let out = rooms(&["sweep", "--seeds", "5..2"], &recipe);
    assert!(!out.status.success());
}
