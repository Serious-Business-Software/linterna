//! The skeleton importers' shared reader (skeletal animation contract, rules 3 and 31): numbers are read from their
//! JSON text exactly, lengths take the asset scale with one rounding, objects keep their file order, colours come
//! from hex, and unsupported features are refused together or dropped with a warning.

use devtools::skel_import::{Features, Obj, hex_color};
use game::Rgba;

#[test]
fn numbers_are_read_exactly() {
    let o = Obj::parse(
        r#"{"a": 0.1, "b": 2.5, "c": 3.5, "d": -1e-3, "e": 1.00000762939453125, "big": 40000}"#,
        "a test object",
    )
    .expect("parses");
    // 0.1 * 3 = 0.3 exactly, so 0.3 * 65536 = 19660.8 rounds to 19661.
    assert_eq!(o.length("a", "3", 65536).expect("a length"), 19661);
    // Ties go to even, once, after the product.
    assert_eq!(o.num("b", 1, 0).expect("b"), 2);
    assert_eq!(o.num("c", 1, 0).expect("c"), 4);
    assert_eq!(o.num("d", 1_000_000, 0).expect("d"), -1000);
    assert_eq!(o.num("e", 65536, 0).expect("e"), 65536);
    assert_eq!(o.length("e", "0.5", 65536).expect("e"), 32768);
    assert_eq!(o.num("missing", 65536, 7).expect("a default"), 7);
    assert_eq!(o.length("missing", "2", 65536).expect("no length"), 0);
    let e = o.num("big", 65536, 0).expect_err("past i32").to_string();
    assert!(e.contains("a test object") && e.contains("big"), "{e}");
}

#[test]
fn objects_keep_file_order_and_types() {
    let o =
        Obj::parse(r#"{"z": 1, "a": {"q": true}, "m": [1, 2], "s": "x"}"#, "o").expect("parses");
    let keys: Vec<&str> = o.fields.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["z", "a", "m", "s"]);
    let inner = o.obj("a", "inner").expect("reads").expect("present");
    assert!(inner.flag("q", false).expect("a flag"));
    assert!(o.flag("none", true).expect("a default"));
    assert_eq!(o.list("m").expect("a list").len(), 2);
    assert_eq!(o.str("s").expect("a string").as_deref(), Some("x"));
    assert!(o.str("z").is_err(), "a number is not a string");
    assert!(Obj::parse("[1]", "a list").is_err());
}

#[test]
fn colours_come_from_hex() {
    assert_eq!(hex_color("ff8000c0"), Some(Rgba::new(255, 128, 0, 192)));
    assert_eq!(hex_color("FF8000C0"), Some(Rgba::new(255, 128, 0, 192)));
    assert_eq!(hex_color("ff8000"), None);
    assert_eq!(hex_color("gg8000c0"), None);
}

#[test]
fn unsupported_features_are_refused_together_or_ignored() {
    let ignore = vec!["clipping".to_string()];
    let mut features = Features::new(&ignore);
    assert!(features.unsupported("clipping", "slot \"a\""));
    assert!(!features.unsupported("blend modes", "slot \"b\""));
    assert!(!features.unsupported("dark colours", "slot \"c\""));
    let e = features.finish("{}".to_string()).expect_err("refused");
    assert_eq!(e.problems.len(), 2);
    let text = e.to_string();
    assert!(
        text.contains("blend modes") && text.contains("dark colours"),
        "{text}"
    );
    let mut features = Features::new(&ignore);
    features.unsupported("clipping", "slot \"a\"");
    let ok = features
        .finish("{}".to_string())
        .expect("only ignored features");
    assert_eq!(ok.warnings, ["ignored clipping (slot \"a\")"]);
}
