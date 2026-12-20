//! Replay-queries contract test 11, RQ-2a part: `check_questions` refuses every malformed question with its field
//! path, and names and kinds come out as written.

use agent::ErrorCode;
use agent::query::{Ask, check_questions};
use serde_json::{Value, json};

fn refused(questions: Value) -> String {
    let list = questions.as_array().unwrap().clone();
    let err = check_questions(&list).unwrap_err();
    assert_eq!(err.code, ErrorCode::BadInputs, "{}", err.message);
    err.message
}

#[test]
fn good_questions_get_their_names_and_kinds() {
    let list = vec![
        json!({"changed": "/scores"}),
        json!({"name": "left paddle", "changed": "/paddle_y/0"}),
        json!({"changed": "/a~1b/~0c"}),
    ];
    let asked = check_questions(&list).unwrap();
    let names: Vec<&str> = asked.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["q0", "left paddle", "q2"]);
    assert_eq!(asked[1].ask, Ask::Changed("/paddle_y/0".into()));
    assert_eq!(asked[0].ask.kind(), "changed");
    assert!(asked[0].ask.reads_state());
}

#[test]
fn the_number_of_questions_is_one_to_thirty_two() {
    assert!(refused(json!([])).starts_with("questions: 0 given"));
    let many: Vec<Value> = (0..33).map(|_| json!({"changed": "/x"})).collect();
    assert!(refused(Value::Array(many.clone())).starts_with("questions: 33 given"));
    assert_eq!(check_questions(&many[..32]).unwrap().len(), 32);
}

#[test]
fn shapes_fields_and_kinds_are_checked_by_path() {
    let m = refused(json!([{"changed": "/x"}, {"changd": "/x"}]));
    assert!(m.starts_with("questions[1]: unknown field `changd`"), "{m}");
    let m = refused(json!([{"changed": 3}]));
    assert!(m.starts_with("questions[0]: "), "{m}");
    let m = refused(json!(["changed"]));
    assert!(m.starts_with("questions[0]: "), "{m}");
    let m = refused(json!([{"name": "only a name"}]));
    assert!(m.starts_with("questions[0]: give exactly one of"), "{m}");
}

#[test]
fn names_are_one_to_sixty_four_characters_and_unique() {
    let m = refused(json!([{"name": "", "changed": "/x"}]));
    assert!(m.starts_with("questions[0].name: "), "{m}");
    let long = "n".repeat(65);
    let m = refused(json!([{"name": long, "changed": "/x"}]));
    assert!(m.starts_with("questions[0].name: "), "{m}");
    let ok = "\u{e9}".repeat(64);
    assert!(check_questions(&[json!({"name": ok, "changed": "/x"})]).is_ok());
    let m = refused(json!([{"changed": "/x"}, {"name": "q0", "changed": "/y"}]));
    assert!(
        m.starts_with("questions[1].name: \"q0\" is already used"),
        "{m}"
    );
}

#[test]
fn changed_refuses_the_root_and_malformed_pointers() {
    let m = refused(json!([{"changed": ""}]));
    assert!(m.starts_with("questions[0].changed: "), "{m}");
    let m = refused(json!([{"changed": "scores"}]));
    assert!(m.starts_with("questions[0].changed: "), "{m}");
    let m = refused(json!([{"changed": "/a~2"}]));
    assert!(m.starts_with("questions[0].changed: "), "{m}");
    let m = refused(json!([{"changed": "/a~"}]));
    assert!(m.starts_with("questions[0].changed: "), "{m}");
}
