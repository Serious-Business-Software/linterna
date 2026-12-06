//! Scripted registrations for profile persistence and migration.

#[allow(dead_code)]
mod input_fixture;
#[allow(dead_code)]
mod input_resolver;
#[allow(dead_code)]
mod input_script;
mod input_settings_cases;
mod input_settings_store;

use input_fixture::fixture;
use input_resolver::manifest;
use input_settings_cases::{changes_at_tick_boundary, invalid_profile_case, legacy_parity_cases};
use input_settings_store::{MemoryProfiles, import_legacy};

#[test]
fn rebind_persists_unbind_and_reset() {
    changes_at_tick_boundary(&manifest(), &mut fixture(), &mut MemoryProfiles::default());
}

#[test]
fn invalid_profile_or_failed_write_keeps_working_bindings() {
    invalid_profile_case(MemoryProfiles::from_bytes);
}

#[test]
fn legacy_bindings_keep_default_stick_and_empty_actions() {
    legacy_parity_cases(import_legacy);
}
