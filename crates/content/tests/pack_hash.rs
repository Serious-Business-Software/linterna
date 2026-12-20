//! MD-3b, conformance test 2: a pack's files and limits, and the canonical pack hash (contract rules 4 to 6).

use content::{ContentError, Limits, Pack, PackHash};

const TINY: &str = r#"{"format":1,"id":"tiny","version":"1.0.0","game":"dodge","title":"Tiny"}"#;

fn with(field: &str) -> String {
    format!(r#"{{"format":1,"id":"tiny","version":"1.0.0","game":"dodge","title":"Tiny",{field}}}"#)
}

fn tiny_files() -> Vec<(String, Vec<u8>)> {
    vec![
        ("levels/one.json".into(), br#"{"n":1}"#.to_vec()),
        ("a.txt".into(), b"hello".to_vec()),
    ]
}

#[test]
fn a_mod_module_must_be_a_file_of_the_pack() {
    let json = with(r#""mods":[{"name":"m","module":"mods/m.wasm","api":1}]"#);
    let err = Pack::from_files("p", json.as_bytes(), vec![], &Limits::DEFAULT).unwrap_err();
    assert!(err.to_string().contains("no file mods/m.wasm"), "{err}");
    let ok = Pack::from_files(
        "p",
        json.as_bytes(),
        vec![("mods/m.wasm".into(), b"\0asm".to_vec())],
        &Limits::DEFAULT,
    );
    assert!(ok.is_ok());
}

#[test]
fn sha256_matches_the_standard_vectors() {
    assert_eq!(
        PackHash::of(b"abc").to_hex(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        PackHash::of(b"").to_hex(),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    let h = PackHash::of(b"abc");
    assert_eq!(PackHash::from_hex(&h.to_hex()), Some(h));
    assert_eq!(h.short(), "ba7816bf8f01");
    assert_eq!(
        PackHash::from_hex("BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"),
        None
    );
}

#[test]
fn the_pack_hash_is_canonical() {
    let a = Pack::from_files("p", TINY.as_bytes(), tiny_files(), &Limits::DEFAULT).unwrap();
    // Computed independently (Python's hashlib) from rule 6's canonical form.
    assert_eq!(
        a.hash().to_hex(),
        "175ec1dd6794abb03f43ff2e75fb785335043828a13e0f94b62eb8719a39fab0"
    );
    let reordered = r#"{ "title": "Tiny", "game": "dodge",
        "version": "1.0.0", "id": "tiny", "format": 1, "mods": [] }"#;
    let mut files = tiny_files();
    files.reverse();
    let b = Pack::from_files("p", reordered.as_bytes(), files, &Limits::DEFAULT).unwrap();
    assert_eq!(a.hash(), b.hash());

    let mut changed = tiny_files();
    changed[1].1 = b"hellp".to_vec();
    let c = Pack::from_files("p", TINY.as_bytes(), changed, &Limits::DEFAULT).unwrap();
    assert_ne!(a.hash(), c.hash());
    let mut moved = tiny_files();
    moved[1].0 = "b.txt".into();
    let d = Pack::from_files("p", TINY.as_bytes(), moved, &Limits::DEFAULT).unwrap();
    assert_ne!(a.hash(), d.hash());
    let retitled = TINY.replace("Tiny", "Tiny!");
    let e = Pack::from_files("p", retitled.as_bytes(), tiny_files(), &Limits::DEFAULT).unwrap();
    assert_ne!(a.hash(), e.hash());
}

#[test]
fn files_are_checked_against_the_limits() {
    let small = Limits::new(Limits {
        files: 1,
        ..Limits::DEFAULT
    });
    let err = Pack::from_files("p", TINY.as_bytes(), tiny_files(), &small).unwrap_err();
    assert!(matches!(err, ContentError::TooLarge { .. }), "{err}");
    let tight = Limits::new(Limits {
        file_bytes: 4,
        ..Limits::DEFAULT
    });
    assert!(Pack::from_files("p", TINY.as_bytes(), tiny_files(), &tight).is_err());
    let dup = vec![("a.txt".into(), vec![1]), ("a.txt".into(), vec![2])];
    let err = Pack::from_files("p", TINY.as_bytes(), dup, &Limits::DEFAULT).unwrap_err();
    assert!(err.to_string().contains("twice"), "{err}");
    let raised = Limits::new(Limits {
        pack_bytes: u64::MAX,
        ..Limits::DEFAULT
    });
    assert_eq!(raised.pack_bytes, Limits::DEFAULT.pack_bytes);
    let p = Pack::from_files("p", TINY.as_bytes(), tiny_files(), &Limits::DEFAULT).unwrap();
    assert_eq!(p.file("a.txt"), Some(&b"hello"[..]));
    assert_eq!(p.file("../a.txt"), None);
    assert_eq!(
        p.paths().map(|p| p.as_str()).collect::<Vec<_>>(),
        ["a.txt", "levels/one.json"]
    );
}
