//! RB contract test 9: the JSON state diff (rules 11 to 14).

use game::state_diff::{Change, MAX_DIFF_ENTRIES, MAX_VALUE_BYTES, StateDiff, diff};
use serde_json::{Value, json};

fn all(base: &Value, branch: &Value) -> StateDiff {
    diff(base, branch, &[], &[], MAX_DIFF_ENTRIES)
}

fn ch(pointer: &str, base: Option<Value>, branch: Option<Value>) -> Change {
    Change {
        pointer: pointer.to_string(),
        base,
        branch,
    }
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn equal_values_have_no_changes() {
    let v = json!({"a": [1, 2, {"b": null}], "c": "x", "d": true});
    let d = all(&v, &v.clone());
    assert_eq!(d.changes, Vec::new());
    assert_eq!((d.count, d.truncated), (0, false));
}

#[test]
fn scalars_types_keys_and_arrays() {
    let base =
        json!({"n": 1, "t": 1, "gone": 5, "arr": [1, 2, 3], "short": [1], "deep": {"x": {"y": 1}}});
    let branch = json!({"n": 2, "t": "1", "new": 6, "arr": [1, 9], "short": [1, 2], "deep": {"x": {"y": 2}}});
    let d = all(&base, &branch);
    assert_eq!(
        d.changes,
        vec![
            ch("/arr/1", Some(json!(2)), Some(json!(9))),
            ch("/arr/2", Some(json!(3)), None),
            ch("/deep/x/y", Some(json!(1)), Some(json!(2))),
            ch("/gone", Some(json!(5)), None),
            ch("/n", Some(json!(1)), Some(json!(2))),
            ch("/new", None, Some(json!(6))),
            ch("/short/1", None, Some(json!(2))),
            ch("/t", Some(json!(1)), Some(json!("1"))),
        ]
    );
    assert_eq!((d.count, d.truncated), (8, false));
}

#[test]
fn a_type_change_of_a_container_is_one_change() {
    let d = all(&json!({"a": {"b": 1}}), &json!({"a": [1]}));
    assert_eq!(
        d.changes,
        vec![ch("/a", Some(json!({"b": 1})), Some(json!([1])))]
    );
    let d = all(&json!(1), &json!(2));
    assert_eq!(d.changes, vec![ch("", Some(json!(1)), Some(json!(2)))]);
}

#[test]
fn keys_are_escaped_and_sorted_by_bytes() {
    let d = all(
        &json!({"a/b": 1, "m~n": 1, "B": 1}),
        &json!({"a/b": 2, "m~n": 2, "B": 2}),
    );
    let pointers: Vec<_> = d.changes.iter().map(|c| c.pointer.as_str()).collect();
    assert_eq!(pointers, ["/B", "/a~1b", "/m~0n"]);
}

#[test]
fn watch_restricts_and_skips_overlaps_and_ignores() {
    let base = json!({"a": {"x": 1, "y": 1}, "b": 1, "c": [1, 2]});
    let branch = json!({"a": {"x": 2, "y": 2}, "b": 2, "c": [1, 3]});
    let watch = strings(&["/c", "/a/x", "/a", "/missing"]);
    let d = diff(&base, &branch, &watch, &[], MAX_DIFF_ENTRIES);
    assert_eq!(
        d.changes,
        vec![
            ch("/c/1", Some(json!(2)), Some(json!(3))),
            ch("/a/x", Some(json!(1)), Some(json!(2))),
            ch("/a/y", Some(json!(1)), Some(json!(2))),
        ]
    );
    let d = diff(
        &base,
        &branch,
        &[],
        &strings(&["/a/x", "/c/1", "/nope"]),
        64,
    );
    let pointers: Vec<_> = d.changes.iter().map(|c| c.pointer.as_str()).collect();
    assert_eq!(pointers, ["/a/y", "/b"]);
    let d = diff(&base, &branch, &strings(&["/a/x"]), &strings(&["/a"]), 64);
    assert_eq!(d.count, 0);
}

#[test]
fn a_watched_pointer_on_one_side_only_is_one_change() {
    let d = diff(&json!({"a": 1}), &json!({}), &strings(&["/a"]), &[], 64);
    assert_eq!(d.changes, vec![ch("/a", Some(json!(1)), None)]);
    let d = diff(&json!({}), &json!({}), &strings(&["/a", "bad"]), &[], 64);
    assert_eq!(d.count, 0);
}

#[test]
fn the_limit_keeps_the_first_and_counts_the_rest() {
    let base = Value::Array((0..100).map(|i| json!(i)).collect());
    let branch = Value::Array((0..100).map(|i| json!(i + 1)).collect());
    let d = all(&base, &branch);
    assert_eq!(d.changes.len(), MAX_DIFF_ENTRIES);
    assert_eq!(d.changes[0].pointer, "/0");
    assert_eq!((d.count, d.truncated), (100, true));
    let d = diff(&base, &branch, &[], &[], 0);
    assert_eq!((d.changes.len(), d.count, d.truncated), (0, 100, true));
}

/// A small deterministic generator (xorshift), so the random cases are the same on every run.
struct Gen(u64);

impl Gen {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn value(&mut self, depth: u32) -> Value {
        let keys = ["a", "b", "c/d", "e~f"];
        match self.below(if depth == 0 { 4 } else { 6 }) {
            0 => Value::Null,
            1 => json!(self.below(3) == 0),
            2 => json!(self.below(4) as i64 - 1),
            3 => json!(keys[self.below(4) as usize]),
            4 => Value::Array((0..self.below(4)).map(|_| self.value(depth - 1)).collect()),
            _ => {
                let mut map = serde_json::Map::new();
                for _ in 0..self.below(4) {
                    map.insert(keys[self.below(4) as usize].into(), self.value(depth - 1));
                }
                Value::Object(map)
            }
        }
    }
}

#[test]
fn random_pairs_diff_exactly_when_unequal_and_pointers_resolve() {
    let mut g = Gen(0x9e37_79b9_7f4a_7c15);
    for _ in 0..2000 {
        let (a, b) = (g.value(3), g.value(3));
        let d = diff(&a, &b, &[], &[], usize::MAX);
        assert_eq!(d.count == 0, a == b, "{a} vs {b}");
        assert_eq!(d.count as usize, d.changes.len());
        for c in &d.changes {
            assert_eq!(
                a.pointer(&c.pointer),
                c.base.as_ref(),
                "{a} {b} {}",
                c.pointer
            );
            assert_eq!(
                b.pointer(&c.pointer),
                c.branch.as_ref(),
                "{a} {b} {}",
                c.pointer
            );
            assert_ne!(c.base, c.branch);
        }
    }
}

#[test]
fn a_parent_anywhere_in_the_list_covers_its_child_and_segments_are_whole() {
    let base = json!({"ball": [1, 1], "balls": 1});
    let branch = json!({"ball": [2, 2], "balls": 2});
    for watch in [
        &["/ball/1", "/ball"][..],
        &["/ball/0", "/ball"],
        &["/ball", "/ball/0"],
        &["/ball", "/ball"],
    ] {
        let d = diff(&base, &branch, &strings(watch), &[], 64);
        let pointers: Vec<_> = d.changes.iter().map(|c| c.pointer.as_str()).collect();
        assert_eq!(pointers, ["/ball/0", "/ball/1"], "{watch:?}");
    }
    let d = diff(&base, &branch, &strings(&["/balls", "/ball"]), &[], 64);
    let pointers: Vec<_> = d.changes.iter().map(|c| c.pointer.as_str()).collect();
    assert_eq!(pointers, ["/balls", "/ball/0", "/ball/1"]);
    let d = diff(&base, &branch, &[], &strings(&["/ball"]), 64);
    assert_eq!(
        d.changes,
        vec![ch("/balls", Some(json!(1)), Some(json!(2)))]
    );
}

#[test]
fn an_ignored_key_on_one_side_only_is_never_reported() {
    let d = diff(
        &json!({"k": 1, "x": 1}),
        &json!({"x": 1}),
        &[],
        &strings(&["/k"]),
        64,
    );
    assert_eq!(d.count, 0);
    let d = diff(
        &json!({"x": 1}),
        &json!({"k": [1, 2], "x": 1}),
        &[],
        &strings(&["/k"]),
        64,
    );
    assert_eq!(d.count, 0);
}

#[test]
fn large_sides_are_elided() {
    let big = Value::Array((0..400).map(|i| json!(i)).collect());
    let bytes = serde_json::to_string(&big).unwrap().len();
    assert!(bytes > MAX_VALUE_BYTES);
    let d = all(&json!({}), &json!({"big": big, "small": [1]}));
    assert_eq!(
        d.changes,
        vec![
            ch("/big", None, Some(json!({"elided": true, "bytes": bytes}))),
            ch("/small", None, Some(json!([1]))),
        ]
    );
}

#[test]
fn a_null_side_survives_json_and_differs_from_an_absent_one() {
    let d = all(&json!({"a": null}), &json!({}));
    assert_eq!(d.changes, vec![ch("/a", Some(Value::Null), None)]);
    let text = serde_json::to_string(&d).unwrap();
    assert_eq!(
        text,
        r#"{"changes":[{"pointer":"/a","base":null}],"count":1,"truncated":false}"#
    );
    let back: StateDiff = serde_json::from_str(&text).unwrap();
    assert_eq!(back, d);
}
