mod support;

use support::TempRepo;
use xtask::gate::remote::payload;

/// The payload's JSON header line and the bundle bytes after it.
fn split(bytes: &[u8]) -> (serde_json::Value, Vec<u8>) {
    let at = bytes
        .iter()
        .position(|&b| b == b'\n')
        .expect("a header line");
    let header = serde_json::from_slice(&bytes[..at]).expect("the header is JSON");
    (header, bytes[at + 1..].to_vec())
}

#[test]
fn the_payload_carries_the_shas_flags_held_out_files_and_a_bundle() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("a.txt", "a\n")]);
    let candidate = repo.commit(&[("b.txt", "b\n")]);
    let held = repo.path.join("corpus/held-out");
    std::fs::create_dir_all(&held).unwrap();
    std::fs::write(held.join("x-1m.json"), "{\"name\": \"x-1m\"}").unwrap();
    std::fs::write(held.join("notes.txt"), "not a scenario").unwrap();
    let args = vec![
        "--full".to_string(),
        "--no-test-reason".into(),
        "docs".into(),
    ];
    let bytes = payload(&repo.path, &candidate, &parent, &candidate, &args, &held).unwrap();
    let (header, bundle) = split(&bytes);
    assert_eq!(header["gate"], candidate.as_str());
    assert_eq!(header["parent"], parent.as_str());
    assert_eq!(header["candidate"], candidate.as_str());
    assert_eq!(header["args"], serde_json::json!(args));
    assert_eq!(
        header["held_out"],
        serde_json::json!({"x-1m.json": "{\"name\": \"x-1m\"}"})
    );
    let file = repo.path.join("p.bundle");
    std::fs::write(&file, bundle).unwrap();
    let heads = repo.git(&["bundle", "list-heads", file.to_str().unwrap()]);
    assert!(
        heads.contains(&parent) && heads.contains(&candidate),
        "{heads}"
    );
    let left = repo.git(&["for-each-ref", "refs/linterna-remote"]);
    assert_eq!(left, "", "temporary refs were left behind");
}

#[test]
fn a_missing_held_out_directory_sends_none() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("a.txt", "a\n")]);
    let candidate = repo.commit(&[("b.txt", "b\n")]);
    let held = repo.path.join("nowhere/held-out");
    let bytes = payload(&repo.path, &candidate, &parent, &candidate, &[], &held).unwrap();
    let (header, _) = split(&bytes);
    assert_eq!(header["held_out"], serde_json::json!({}));
}

#[test]
fn an_unknown_commit_is_an_error() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[("a.txt", "a\n")]);
    let held = repo.path.join("held-out");
    let missing = "0123456789012345678901234567890123456789";
    assert!(payload(&repo.path, &parent, &parent, missing, &[], &held).is_err());
}
