//! Conformance test 4 of the on-demand tools contract, splicing values into JSON text (rules 10 and 11).

use core::ops::Range;
use fixed::rand;
use serde_json::{Map, Value, json};
use tools::{Edit, SpliceError, splice};

fn edit(path: &str, new: Value) -> Edit {
    Edit {
        path: path.into(),
        old: Value::Null,
        new,
    }
}

/// One edit that needs nothing from the completed config.
fn one(text: &str, path: &str, new: Value) -> Result<String, SpliceError> {
    splice(text, &[edit(path, new)], &Value::Null)
}

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e} in {text}"))
}

/// Writes random JSON text, noting the pointer and the bytes of every value in it, so that the expected text of a splice
/// needs no parser.
struct Writer {
    seed: u32,
    drawn: u32,
    text: String,
    spans: Vec<(String, Range<usize>)>,
}

/// Keys as pointers and as JSON text, some escaped. Few, so names repeat at different depths and in one object.
const KEYS: [(&str, &str); 8] = [
    ("a", r#""a""#),
    ("a", r#""\u0061""#),
    ("b", r#""b""#),
    ("0", r#""0""#),
    ("", r#""""#),
    ("x~1y~0", r#""x\/y~""#),
    ("\u{e9}\u{1f600}", r#""\u00e9\ud83d\ude00""#),
    ("{\",:]", r#""{\",:]""#),
];

const SCALARS: [&str; 12] = [
    "0",
    "-12",
    "16.0",
    "1.50e+2",
    "18446744073709551615",
    "true",
    "false",
    "null",
    r#""""#,
    r#""}],\"{ \\""#,
    r#""\ud83d\ude00 \u0041""#,
    r#""plain é""#,
];

impl Writer {
    fn new(seed: u32) -> Writer {
        let mut writer = Writer {
            seed,
            drawn: 0,
            text: String::new(),
            spans: Vec::new(),
        };
        writer.space();
        writer.value("", 0);
        writer.space();
        writer
    }

    fn draw(&mut self, below: usize) -> usize {
        self.drawn += 1;
        rand(self.seed, self.drawn, 0, 0) as usize % below
    }

    fn space(&mut self) {
        let spaces = ["", "", " ", "\r\n", "\n\t", "\r\n    ", " \t ", "\n\n  "];
        let n = self.draw(spaces.len());
        self.text += spaces[n];
    }

    fn value(&mut self, path: &str, depth: usize) {
        let start = self.text.len();
        let kind = if depth == 0 { 0 } else { self.draw(4) };
        match kind {
            0 | 1 if depth < 4 => {
                let object = kind == 0;
                self.text.push(if object { '{' } else { '[' });
                self.space();
                let count = self.draw(5);
                for i in 0..count {
                    if i > 0 {
                        self.text.push(',');
                        self.space();
                    }
                    let mut at = format!("{path}/{i}");
                    if object {
                        let n = self.draw(KEYS.len());
                        at = format!("{path}/{}", KEYS[n].0);
                        self.text += KEYS[n].1;
                        self.space();
                        self.text.push(':');
                        self.space();
                        // The last of two equal keys is the one that counts, so nothing in the first can be named.
                        let within = format!("{at}/");
                        self.spans
                            .retain(|(p, _)| *p != at && !p.starts_with(&within));
                    }
                    self.value(&at, depth + 1);
                    self.space();
                }
                self.text.push(if object { '}' } else { ']' });
            }
            _ => {
                let n = self.draw(SCALARS.len());
                self.text += SCALARS[n];
            }
        }
        self.spans.push((path.into(), start..self.text.len()));
    }
}

fn new_value(n: usize) -> Value {
    let values = json!([31457, "0.3", 0.1, false, "q\"\\\n\u{e9}", {"custom": [1, 2]}, -7, null]);
    values[n % 8].clone()
}

#[test]
fn a_splice_changes_one_value_and_no_other_byte() {
    let (mut crlf, mut deep) = (0, 0);
    for seed in 0..3000 {
        let mut doc = Writer::new(seed);
        let before = parse(&doc.text);
        for _ in 0..4 {
            let n = doc.draw(doc.spans.len());
            let (path, span) = doc.spans[n].clone();
            let new = new_value(doc.draw(8));
            let text = &doc.text;
            let spliced = one(text, &path, new.clone()).unwrap();
            let expected = format!("{}{new}{}", &text[..span.start], &text[span.end..]);
            assert_eq!(spliced, expected, "seed {seed}, {path:?} in {text}");
            let mut value = before.clone();
            *value.pointer_mut(&path).unwrap() = new;
            assert_eq!(parse(&spliced), value, "seed {seed}, {path:?} in {text}");
            crlf += usize::from(text.contains("\r\n"));
            deep += usize::from(path.matches('/').count() > 2);
        }
    }
    assert!(crlf > 1000 && deep > 1000, "{crlf} with CRLF, {deep} deep");
}

#[test]
fn a_missing_key_is_added_and_no_byte_is_lost() {
    let mut added = 0;
    for seed in 0..3000 {
        let mut doc = Writer::new(seed);
        let before = parse(&doc.text);
        let objects: Vec<String> = doc.spans.iter().map(|(path, _)| path.clone()).collect();
        let objects = objects
            .into_iter()
            .filter(|path| before.pointer(path).unwrap().is_object());
        for (i, parent) in objects.enumerate() {
            let new = new_value(doc.draw(8));
            // Alone, or below a parent that is missing too.
            let nested = i % 2 == 1;
            let path = match nested {
                true => format!("{parent}/n~1w/list/1"),
                false => format!("{parent}/n~1w"),
            };
            let whole = match nested {
                true => json!({"list": [1, new.clone()], "more": {"k": "\n"}}),
                false => new.clone(),
            };
            let mut after = before.clone();
            let object = after.pointer_mut(&parent).unwrap().as_object_mut().unwrap();
            object.insert("n/w".into(), whole);
            // The completed config still has the old value there: the edit's own is what is written.
            let mut completed = after.clone();
            *completed.pointer_mut(&path).unwrap() = json!("old");

            let text = &doc.text;
            let spliced = splice(text, &[edit(&path, new)], &completed).unwrap();
            assert_eq!(parse(&spliced), after, "seed {seed}, {path:?} in {text}");
            let same = |(a, b): &(u8, u8)| a == b;
            let front = text.bytes().zip(spliced.bytes()).take_while(same).count();
            let back = text.bytes().rev().zip(spliced.bytes().rev());
            let back = back.take_while(same).count();
            assert!(front + back >= text.len(), "{text} became {spliced}");
            added += 1;
        }
    }
    assert!(added > 3000, "{added} added");
}

/// Splices one edit with `completed` as the running config, and compares the whole text.
fn check(text: &str, path: &str, completed: Value, expected: &str) {
    let new = completed.pointer(path).unwrap().clone();
    let spliced = splice(text, &[edit(path, new)], &completed).unwrap();
    assert_eq!(spliced, expected);
    parse(&spliced);
}

#[test]
fn a_key_missing_at_the_top_goes_last_and_is_indented_as_its_siblings() {
    let full = json!({"c": 3});
    check(
        "{\n    \"b\": 1,\n    \"a\": 2\n}\n",
        "/c",
        full.clone(),
        "{\n    \"b\": 1,\n    \"a\": 2,\n    \"c\": 3\n}\n",
    );
    check(
        "{\r\n\t\"b\" : 1\r\n}\r\n",
        "/c",
        full.clone(),
        "{\r\n\t\"b\" : 1,\r\n\t\"c\" : 3\r\n}\r\n",
    );
    // A blank line before the last sibling is not copied.
    check(
        "{\n  \"a\": 1,\n\n  \"b\": 2\n}",
        "/c",
        full.clone(),
        "{\n  \"a\": 1,\n\n  \"b\": 2,\n  \"c\": 3\n}",
    );
    for (text, expected) in [
        (r#"{"a": 1}"#, r#"{"a": 1, "c": 3}"#),
        (r#"{"a":1}"#, r#"{"a":1,"c":3}"#),
        (r#"{ "a": 1, "b": 2 }"#, r#"{ "a": 1, "b": 2, "c": 3 }"#),
    ] {
        check(text, "/c", full.clone(), expected);
    }
}

#[test]
fn a_nested_key_goes_in_its_nearest_parent() {
    check(
        "{\n  \"a\": {\n    \"b\": 1\n  },\n  \"z\": 0\n}",
        "/a/c",
        json!({"a": {"b": 1, "c": 3}, "z": 0}),
        "{\n  \"a\": {\n    \"b\": 1,\n    \"c\": 3\n  },\n  \"z\": 0\n}",
    );
    // An object on one line in a file of many.
    check(
        "{\n  \"a\": {\"b\": 1},\n  \"z\": 0\n}",
        "/a/c",
        json!({"a": {"b": 1, "c": 3}, "z": 0}),
        "{\n  \"a\": {\"b\": 1, \"c\": 3},\n  \"z\": 0\n}",
    );
}

#[test]
fn a_key_in_an_empty_object_is_indented_as_the_file_is() {
    let full = json!({"a": {"c": 3}});
    for (text, expected) in [
        ("{\"a\": {}}\n", "{\"a\": {\"c\": 3}}\n"),
        (
            "{\n    \"a\": {}\n}\n",
            "{\n    \"a\": {\n        \"c\": 3\n    }\n}\n",
        ),
        (
            "{\r\n\t\"a\": {\r\n\t}\r\n}",
            "{\r\n\t\"a\": {\r\n\t\t\"c\": 3\r\n\t}\r\n}",
        ),
    ] {
        check(text, "/a/c", full.clone(), expected);
    }
    check("{}", "/c", json!({"c": 3}), "{\n  \"c\": 3\n}");
    check("{}\r\n", "/c", json!({"c": 3}), "{\r\n  \"c\": 3\r\n}\r\n");
}

#[test]
fn a_missing_parent_comes_whole_from_the_completed_config() {
    let full = json!({"a": 1, "jump": {"height": 5, "air": {"drag": 2, "on": true}}});
    check(
        "{\r\n    \"a\": 1\r\n}",
        "/jump/air/drag",
        full.clone(),
        "{\r\n    \"a\": 1,\r\n    \"jump\": {\r\n        \"air\": {\r\n            \"drag\": 2,\r\n            \"on\": true\r\n        },\r\n        \"height\": 5\r\n    }\r\n}",
    );
    // Two edits below one missing parent: the first adds it, the second changes it.
    let edits = [
        edit("/jump/height", json!(6)),
        edit("/jump/air/drag", json!(7)),
    ];
    let text = splice(r#"{"a":1}"#, &edits, &full).unwrap();
    assert_eq!(
        text,
        r#"{"a":1,"jump":{"air":{"drag":7,"on":true},"height":6}}"#
    );
}

#[test]
fn escaped_repeated_and_duplicate_keys() {
    let text = r#"{"a": {"a": 1, "\u0061": 2}, "b": {"a": 3}, "x/y": {"~": 4}, "b": {"a": 5}}"#;
    for (path, old, new) in [
        ("/a/a", r#""\u0061": 2"#, r#""\u0061": 9"#),
        ("/b/a", r#""b": {"a": 5}"#, r#""b": {"a": 9}"#),
        ("/x~1y/~0", r#""~": 4"#, r#""~": 9"#),
    ] {
        let spliced = one(text, path, json!(9)).unwrap();
        assert_eq!(spliced, text.replace(old, new), "{path}");
        assert_eq!(parse(&spliced).pointer(path), Some(&json!(9)));
    }
}

#[test]
fn what_cannot_be_written_is_refused() {
    let at = |path: &str| path.to_string();
    let text = r#"{"list": [1, {"x": 2}], "n": 3, "none": null}"#;
    for path in [
        "/list/2",
        "/list/01",
        "/list/+1",
        "/list/-",
        "/list/x",
        "/list/2/x",
    ] {
        let refused = one(text, path, json!(1));
        assert_eq!(refused, Err(SpliceError::MissingItem(at(path))));
    }
    for path in ["/n/x", "/none/x", "/list/0/x"] {
        let refused = one(text, path, json!(1));
        assert_eq!(refused, Err(SpliceError::NotAParent(at(path))));
    }
    let refused = one(text, "n", json!(1));
    assert_eq!(refused, Err(SpliceError::NotAPointer(at("n"))));
    let refused = one(text, "/new/key", json!(1));
    assert_eq!(refused, Err(SpliceError::Incomplete(at("/new/key"))));
    for broken in ["", "{", "{\"n\": 3,}", "{\"n\": 3} // note", "\u{feff}{}"] {
        let refused = one(broken, "/n", json!(1));
        assert!(matches!(refused, Err(SpliceError::NotJson(_))), "{broken}");
    }
    assert_eq!(splice(text, &[], &Value::Null), Ok(text.into()));
}

#[test]
fn a_long_file_with_deep_nesting_is_spliced() {
    let mut map = Map::new();
    for i in 0..5000 {
        map.insert(format!("k{i}"), json!([i, {"v": i}]));
    }
    let nest = format!("{}{{\"in\": 1}}{}", "[".repeat(100), "]".repeat(100));
    map.insert("deep".into(), parse(&nest));
    let text = serde_json::to_string_pretty(&map).unwrap();
    let path = format!("/deep{}/in", "/0".repeat(100));
    let edits = [edit("/k4999/1/v", json!(-1)), edit(&path, json!(-2))];
    let mut expected = parse(&text);
    for edit in &edits {
        *expected.pointer_mut(&edit.path).unwrap() = edit.new.clone();
    }
    assert_eq!(
        parse(&splice(&text, &edits, &Value::Null).unwrap()),
        expected
    );
}
