//! MD-4b, conformance test 3: folder packs equal their `.lpak` and refuse links and traversal (contract rules 2, 4
//! and 8).

use content::{ContentError, Limits, Pack};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

const MANIFEST: &str =
    r#"{"format":1,"id":"tiny","version":"1.0.0","game":"dodge","title":"Tiny"}"#;

fn pack() -> Pack {
    let files = vec![
        (
            "a.txt".to_string(),
            b"hello hello hello hello hello hello".to_vec(),
        ),
        ("levels/one.json".to_string(), br#"{"n":1}"#.to_vec()),
        ("z.bin".to_string(), (0..=255u8).collect()),
    ];
    Pack::from_files("tiny", MANIFEST.as_bytes(), files, &Limits::DEFAULT).unwrap()
}

fn temp_dir(tag: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "content-{tag}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_folder(dir: &std::path::Path) {
    std::fs::write(dir.join("pack.json"), MANIFEST).unwrap();
    std::fs::write(dir.join("a.txt"), b"hello hello hello hello hello hello").unwrap();
    std::fs::create_dir_all(dir.join("levels")).unwrap();
    std::fs::write(dir.join("levels/one.json"), br#"{"n":1}"#).unwrap();
    std::fs::write(dir.join("z.bin"), (0..=255u8).collect::<Vec<u8>>()).unwrap();
}

#[test]
fn a_folder_pack_equals_its_lpak() {
    let dir = temp_dir("folder");
    write_folder(&dir);
    std::fs::write(dir.join(".DS_Store"), b"junk").unwrap();
    std::fs::create_dir_all(dir.join(".git/objects")).unwrap();
    std::fs::write(dir.join(".git/objects/x"), b"junk").unwrap();
    let p = Pack::from_folder(&dir, &Limits::DEFAULT).unwrap();
    assert_eq!(p, pack());
    let back = Pack::from_lpak(&p.to_lpak(true), &Limits::DEFAULT).unwrap();
    assert_eq!(back.hash(), p.hash());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn folders_refuse_bad_names_and_size() {
    let dir = temp_dir("names");
    write_folder(&dir);
    std::fs::write(dir.join("Thumbs.db"), b"x").unwrap();
    let err = Pack::from_folder(&dir, &Limits::DEFAULT).unwrap_err();
    assert!(
        err.to_string().contains("Thumbs.db") && err.to_string().contains("lowercase"),
        "{err}"
    );
    std::fs::remove_file(dir.join("Thumbs.db")).unwrap();
    let tight = Limits::new(Limits {
        file_bytes: 100,
        ..Limits::DEFAULT
    });
    let err = Pack::from_folder(&dir, &tight).unwrap_err();
    assert!(matches!(err, ContentError::TooLarge { .. }), "{err}");
    std::fs::remove_file(dir.join("pack.json")).unwrap();
    assert!(Pack::from_folder(&dir, &Limits::DEFAULT).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn folders_refuse_links_at_any_depth() {
    let outside = temp_dir("outside");
    std::fs::write(outside.join("secret.txt"), b"secret").unwrap();
    for (link, target) in [
        ("leak.txt", outside.join("secret.txt")),
        ("leakdir", outside.clone()),
        ("levels/deep.txt", outside.join("secret.txt")),
    ] {
        let dir = temp_dir("links");
        write_folder(&dir);
        std::os::unix::fs::symlink(&target, dir.join(link)).unwrap();
        let err = Pack::from_folder(&dir, &Limits::DEFAULT).unwrap_err();
        assert!(matches!(err, ContentError::Symlink { .. }), "{link}: {err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
    let dir = temp_dir("rootlink");
    write_folder(&dir);
    let link = outside.join("link-to-pack");
    std::os::unix::fs::symlink(&dir, &link).unwrap();
    assert!(matches!(
        Pack::from_folder(&link, &Limits::DEFAULT),
        Err(ContentError::Symlink { .. })
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&outside);
}

#[test]
fn a_tree_of_empty_folders_stops_at_the_entries_cap() {
    let dir = temp_dir("empty-tree");
    write_folder(&dir);
    for i in 0..40 {
        std::fs::create_dir_all(dir.join(format!("e{i}"))).unwrap();
        std::fs::create_dir_all(dir.join(format!(".skip{i}"))).unwrap();
    }
    let few = Limits::new(Limits {
        entries: 30,
        ..Limits::DEFAULT
    });
    let err = Pack::from_folder(&dir, &few).unwrap_err();
    assert!(matches!(err, ContentError::TooLarge { .. }), "{err}");
    assert!(err.to_string().contains("entries"), "{err}");
    let pack = Pack::from_folder(&dir, &Limits::DEFAULT).unwrap();
    // The folders do not count as files, so the same pack fits a files cap that the walk exceeds.
    let files = pack.paths().count() as u32;
    let tight = Limits::new(Limits {
        files,
        ..Limits::DEFAULT
    });
    assert!(Pack::from_lpak(&pack.to_lpak(false), &tight).is_ok());
    assert!(Pack::from_folder(&dir, &tight).is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}
