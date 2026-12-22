//! A program that is not an app with the `LinternaServices` framework in it has no App Store (HS-13b). That is
//! every test, tool and desktop build, on every system.

use store::StoreBackend;

#[test]
fn a_program_without_the_framework_has_no_app_store() {
    assert!(apple_services::app_store().map(|s| s.id()).is_none());
}
