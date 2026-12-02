//! The agent's `--set` overrides are the game crate's, re-exported.

#[test]
fn the_agent_overrides_are_the_game_overrides() {
    assert_eq!(
        std::any::TypeId::of::<agent::overrides::OverrideError>(),
        std::any::TypeId::of::<game::overrides::OverrideError>()
    );
}
