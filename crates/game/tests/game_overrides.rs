//! `--set` overrides live in the game crate, below both the runtime and the agent interface.

use game::overrides::{OverrideError, apply_overrides};
use serde_json::json;

#[test]
fn overrides_replace_values_and_reject_missing_pointers() {
    let mut c = json!({"p2": "human"});
    apply_overrides(&mut c, &["/p2=\"bot\"".to_string()]).unwrap();
    assert_eq!(c, json!({"p2": "bot"}));
    assert!(matches!(
        apply_overrides(&mut c, &["/nope=1".to_string()]),
        Err(OverrideError::MissingPointer { .. })
    ));
}
