//! The `ui` command adds one command and one response to the agent protocol.

use agent::{Command, Response};

fn variants(schema: &schemars::Schema) -> usize {
    let value = schema.as_value();
    ["oneOf", "anyOf"]
        .iter()
        .find_map(|k| value.get(k).and_then(|v| v.as_array()))
        .map_or(0, |a| a.len())
}

#[test]
fn the_ui_command_brings_the_protocol_to_fourteen_commands_and_eleven_responses() {
    let ui = Command::Ui {
        session: "s1".into(),
        env: None,
    };
    assert!(matches!(ui, Command::Ui { .. }));
    assert_eq!(variants(&schemars::schema_for!(Command)), 14);
    assert_eq!(variants(&schemars::schema_for!(Response)), 11);
    assert_eq!(agent::parse::COMMAND_NAMES.len(), 14);
}
