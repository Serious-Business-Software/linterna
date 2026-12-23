use std::path::PathBuf;
use xtask::gate::checks::static_checks::float_failures;

struct TempWorkspace {
    path: PathBuf,
}

impl TempWorkspace {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("linterna_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp workspace");
        Self { path }
    }

    fn write_files(&self, files: &[(&str, &str)]) {
        for (rel, body) in files {
            let full = self.path.join(rel);
            std::fs::create_dir_all(full.parent().expect("parent dir")).expect("create parents");
            std::fs::write(&full, body).expect("write file");
        }
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn all_six_3d_simulation_crates_are_scanned_for_floats() {
    let repo = TempWorkspace::new("d3_float_free");
    let crates = [
        "scene3d",
        "assets3d",
        "geom3d",
        "physics3d",
        "skel3d",
        "nav3d",
    ];
    let bad: Vec<(String, &'static str)> = crates
        .iter()
        .map(|c| {
            (
                format!("crates/{c}/src/lib.rs"),
                "pub fn leak() -> f32 { 0.5 }\n",
            )
        })
        .collect();
    let bad_refs: Vec<(&str, &str)> = bad.iter().map(|(p, s)| (p.as_str(), *s)).collect();
    repo.write_files(&bad_refs);

    let floats = float_failures(&repo.path);
    for (path, _) in &bad {
        assert!(
            floats.iter().any(|f| f.starts_with(&format!("{path}:1:"))),
            "{path} not flagged: {floats:?}"
        );
    }

    let clean: Vec<(String, &'static str)> = crates
        .iter()
        .map(|c| {
            (
                format!("crates/{c}/src/lib.rs"),
                "pub fn ok() -> i64 { 2 }\n",
            )
        })
        .collect();
    let clean_refs: Vec<(&str, &str)> = clean.iter().map(|(p, s)| (p.as_str(), *s)).collect();
    repo.write_files(&clean_refs);
    assert_eq!(float_failures(&repo.path), Vec::<String>::new());
}
