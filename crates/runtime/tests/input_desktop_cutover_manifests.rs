//! Desktop bindings import into the shared map without losing any existing button.

use runtime::bindings::ActionMap as LegacyMap;
use runtime::input::{Binding, RecordedControl, default_manifest, import_legacy, legacy_manifest};

#[test]
fn the_desktop_manifest_keeps_every_existing_button_including_sleep() {
    let legacy = LegacyMap::default();
    let manifest = legacy_manifest(&legacy);
    assert_eq!(manifest.targets["sleep"], RecordedControl::Button(6));
    assert_eq!(legacy_manifest(&legacy).targets, default_manifest().targets);
    assert!(
        default_manifest().defaults[0].get("sleep").is_some_and(
            |binding| matches!(binding, Binding::Button(sources) if !sources.is_empty())
        )
    );

    let minimal = LegacyMap::from_json(
        r#"{"deadzone":0.3,"players":[{"move_down":["key:KeyT"],"action":[]}]}"#,
    )
    .unwrap();
    let map = import_legacy(&minimal).unwrap();
    assert!(map.binding(0, "sleep").is_none());
    assert_eq!(map.deadzone(), 0.3);
}
