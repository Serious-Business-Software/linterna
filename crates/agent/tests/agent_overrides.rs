use agent::overrides::{OverrideError, apply_overrides};
use serde_json::json;

#[test]
fn agent_overrides_replace_values_and_name_bad_pointers() {
    let mut c = json!({"p2": "human", "inner": {"n": 1}});
    apply_overrides(
        &mut c,
        &["/p2=\"bot\"".to_string(), "/inner/n=5".to_string()],
    )
    .unwrap();
    assert_eq!(c, json!({"p2": "bot", "inner": {"n": 5}}));
    let e = apply_overrides(&mut c, &["/nope=1".to_string()]).unwrap_err();
    assert_eq!(
        e,
        OverrideError::MissingPointer {
            pointer: "/nope".into()
        }
    );
    assert!(e.to_string().contains("/nope"), "{e}");
}
