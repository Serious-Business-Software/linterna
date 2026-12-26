//! Regression test for USTAR splitting when a multi-byte UTF-8 character straddles byte 156.

use build_linux::archive::{TarEntry, write_tar_gz};
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT_ID: AtomicU32 = AtomicU32::new(0);

#[test]
fn tar_gz_splits_long_utf8_path_crossing_prefix_boundary_without_panicking() {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "build-linux-archive-utf8-{}-{id}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let dest = dir.join("utf8.tar.gz");
    // Byte 154 is `/`, bytes 155..157 hold `é` (0xC3 0xA9), straddling byte index 156.
    let long_utf8 = format!("{}/\u{00e9}/clip.ogv", "a".repeat(154));
    assert!(long_utf8.len() > 156);
    assert!(!long_utf8.is_char_boundary(156));

    let entry = TarEntry {
        path: long_utf8.clone(),
        bytes: b"ogv-bytes".to_vec(),
        mode: 0o644,
    };
    write_tar_gz(&dest, &[entry]).expect("UTF-8 path splittable at byte 154 must succeed");

    let gz = std::fs::read(&dest).unwrap();
    let tar = miniz_oxide::inflate::decompress_to_vec(&gz[10..gz.len() - 8]).unwrap();
    let name = std::str::from_utf8(&tar[0..100])
        .unwrap()
        .trim_end_matches('\0');
    let prefix = std::str::from_utf8(&tar[345..500])
        .unwrap()
        .trim_end_matches('\0');
    assert_eq!(format!("{prefix}/{name}"), long_utf8);

    let _ = std::fs::remove_dir_all(&dir);
}
