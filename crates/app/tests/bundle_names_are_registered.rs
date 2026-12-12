//! Every name an app bundle's executable may carry is a game the built-in catalog serves, so a bundle named after
//! one never opens to an unknown-game error (a game that moves out of the engine leaves the list with its entry).

use app::registry::{self, Catalog};

#[test]
fn every_bundle_name_is_a_registered_game() {
    let names = Catalog::builtin().names();
    for name in registry::games() {
        assert!(
            names.contains(name),
            "bundle name {name:?} is not a registered game; registered: {names:?}"
        );
    }
}
