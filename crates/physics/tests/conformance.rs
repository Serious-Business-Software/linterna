//! Contract fixtures shared by the scripted profile and future solver registrations.

mod fixtures;

#[test]
fn body_kinds_and_commands_commit_in_tick_order() {
    fixtures::scripted("fixture-body-commands", fixtures::body_commands());
}

#[test]
fn convex_shapes_and_tile_seams_obey_geometry_rules() {
    fixtures::scripted("fixture-geometry", fixtures::geometry());
}

#[test]
fn layers_sensors_and_removal_emit_sorted_edges() {
    fixtures::scripted("fixture-sensors", fixtures::sensors());
}

#[test]
fn casts_include_endpoints_and_break_ties_by_id() {
    fixtures::scripted("fixture-casts", fixtures::casts());
}

#[test]
fn tile_edits_change_contact_and_queries_on_commit() {
    fixtures::scripted("fixture-tile-edits", fixtures::tile_edits());
}

#[test]
fn stacks_settle_and_sleep_then_wake() {
    fixtures::scripted("fixture-stack", fixtures::stack());
}

#[test]
fn distance_revolute_prismatic_and_weld_hold_under_load() {
    fixtures::scripted("fixture-joints", fixtures::joints());
}

#[test]
fn ccd_blocks_thin_walls_and_moving_pairs() {
    fixtures::scripted("fixture-ccd", fixtures::ccd());
}

#[test]
fn character_handles_slopes_steps_and_one_way_platforms() {
    fixtures::scripted("fixture-character", fixtures::character());
}

#[test]
fn invalid_geometry_and_numeric_limits_fail_atomically() {
    fixtures::scripted("fixture-invalid", fixtures::invalid());
}

#[test]
fn rollback_preserves_contacts_sleep_and_sensor_history() {
    fixtures::scripted_rollback();
}

#[test]
fn debug_queries_leave_step_and_snapshot_unchanged() {
    fixtures::scripted("fixture-debug", fixtures::debug());
}

#[test]
fn physics_game_replay_verifies_and_seeks() {
    fixtures::verify_replay();
}
