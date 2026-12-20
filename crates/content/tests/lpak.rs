//! MD-4a, conformance test 3: `.lpak` round-trips and refuses damage (contract rules 4 and 7).

use content::{ContentError, Limits, Pack};
use proptest::prelude::*;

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

fn container_problem(bytes: &[u8]) -> String {
    match Pack::from_lpak(bytes, &Limits::DEFAULT) {
        Err(e) => e.to_string(),
        Ok(_) => panic!("damaged .lpak accepted"),
    }
}

#[test]
fn lpak_round_trips_stored_and_compressed() {
    let p = pack();
    for compress in [false, true] {
        let bytes = p.to_lpak(compress);
        let back = Pack::from_lpak(&bytes, &Limits::DEFAULT).unwrap();
        assert_eq!(back, p);
        assert_eq!(back.hash(), p.hash());
    }
    assert!(p.to_lpak(true).len() < p.to_lpak(false).len());
}

#[test]
fn lpak_refuses_damage() {
    let good = pack().to_lpak(true);
    assert!(container_problem(b"ZPAK").contains("LPAK"));
    let mut v2 = good.clone();
    v2[4] = 2;
    assert!(container_problem(&v2).contains("newer Linterna"));
    let mut extra = good.clone();
    extra.push(0);
    assert!(container_problem(&extra).contains("after the last file"));
    for cut in 0..good.len() {
        assert!(
            Pack::from_lpak(&good[..cut], &Limits::DEFAULT).is_err(),
            "cut at {cut}"
        );
    }
    let stored = pack().to_lpak(false);
    let last = stored.len() - 1;
    let mut flipped = stored.clone();
    flipped[last] ^= 1;
    assert!(matches!(
        Pack::from_lpak(&flipped, &Limits::DEFAULT),
        Err(ContentError::Hash { .. })
    ));
}

/// One raw table entry: path, method, size, stored bytes, digest.
type RawEntry<'a> = (&'a str, u8, u64, &'a [u8], [u8; 32]);

/// Builds a container by hand from raw entries, to test what `to_lpak` never writes.
fn raw(entries: &[RawEntry]) -> Vec<u8> {
    let mut out = b"LPAK".to_vec();
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&(MANIFEST.len() as u32).to_le_bytes());
    out.extend_from_slice(MANIFEST.as_bytes());
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for (path, method, size, data, digest) in entries {
        out.extend_from_slice(&(path.len() as u16).to_le_bytes());
        out.extend_from_slice(path.as_bytes());
        out.push(*method);
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(data.len() as u64).to_le_bytes());
        out.extend_from_slice(digest);
    }
    for e in entries {
        out.extend_from_slice(e.3);
    }
    out
}

fn sha(bytes: &[u8]) -> [u8; 32] {
    content::PackHash::of(bytes).0
}

#[test]
fn lpak_refuses_bad_tables() {
    let ok = raw(&[("a", 0, 1, b"x", sha(b"x")), ("b", 0, 1, b"y", sha(b"y"))]);
    assert!(Pack::from_lpak(&ok, &Limits::DEFAULT).is_ok());
    let unsorted = raw(&[("b", 0, 1, b"y", sha(b"y")), ("a", 0, 1, b"x", sha(b"x"))]);
    assert!(container_problem(&unsorted).contains("out of order"));
    let dup = raw(&[("a", 0, 1, b"x", sha(b"x")), ("a", 0, 1, b"x", sha(b"x"))]);
    assert!(container_problem(&dup).contains("out of order or repeated"));
    assert!(container_problem(&raw(&[("a", 7, 1, b"x", sha(b"x"))])).contains("unknown method"));
    assert!(container_problem(&raw(&[("a", 0, 2, b"x", sha(b"x"))])).contains("differs"));
    assert!(container_problem(&raw(&[("../a", 0, 1, b"x", sha(b"x"))])).contains("not allowed"));
    let big = vec![0u8; 100_000];
    let bomb = miniz_oxide::deflate::compress_to_vec(&big, 9);
    let declared_small = raw(&[("a", 1, 1024, &bomb, sha(&big))]);
    assert!(container_problem(&declared_small).contains("inflate"));
    let declared_large = raw(&[("a", 1, 200_000, &bomb, sha(&big))]);
    assert!(container_problem(&declared_large).contains("inflate"));
    let huge = raw(&[("a", 0, u64::MAX, b"x", sha(b"x"))]);
    assert!(Pack::from_lpak(&huge, &Limits::DEFAULT).is_err());
    let few = Limits::new(Limits {
        files: 1,
        ..Limits::DEFAULT
    });
    assert!(matches!(
        Pack::from_lpak(&ok, &few),
        Err(ContentError::TooLarge { .. })
    ));
    let mut long_manifest = b"LPAK".to_vec();
    long_manifest.extend_from_slice(&1u32.to_le_bytes());
    long_manifest.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        Pack::from_lpak(&long_manifest, &Limits::DEFAULT),
        Err(ContentError::TooLarge { .. })
    ));
}

#[test]
fn lpak_checks_the_table_before_inflating() {
    // Two files that each fit `file_bytes` but together pass `pack_bytes` are refused from the table alone, before
    // their (garbage) data is inflated.
    let small = Limits::new(Limits {
        pack_bytes: 10,
        ..Limits::DEFAULT
    });
    let two = raw(&[("a", 1, 8, b"zz", [0; 32]), ("b", 1, 8, b"zz", [0; 32])]);
    let err = Pack::from_lpak(&two, &small).unwrap_err();
    assert!(matches!(err, ContentError::TooLarge { .. }), "{err}");
    // A table whose stored lengths disagree with the data that follows is refused before any data is read.
    let mut short = raw(&[("a", 1, 8, b"zz", [0; 32])]);
    short.pop();
    assert!(
        container_problem(&short).contains("the file table stores 2 bytes of data but 1 follow it")
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]
    #[test]
    fn random_damage_never_panics(flips in proptest::collection::vec((any::<usize>(), any::<u8>()), 1..8)) {
        let mut bytes = pack().to_lpak(true);
        for (at, x) in flips {
            let i = at % bytes.len();
            bytes[i] ^= x;
        }
        let _ = Pack::from_lpak(&bytes, &Limits::DEFAULT);
    }
}
