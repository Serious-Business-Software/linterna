use agent::overrides::OverrideError;
use serde_json::json;

#[test]
fn app_overrides_is_the_agent_logic() {
    let mut c = json!({"p2": "human"});
    let e: agent::overrides::OverrideError =
        app::overrides::apply_overrides(&mut c, &["/p2=bot".to_string()]).unwrap_err();
    assert!(
        matches!(&e, OverrideError::BadJson { pointer, .. } if pointer == "/p2"),
        "{e}"
    );
}
