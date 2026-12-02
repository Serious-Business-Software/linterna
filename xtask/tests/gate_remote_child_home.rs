use std::ffi::OsString;
use xtask::gate::env::child_home;

#[test]
fn children_get_their_own_home_only_with_an_identity() {
    let home = Some(OsString::from("/work/home"));
    assert_eq!(child_home(Some((1000, 1000)), home.clone()), home);
    assert_eq!(child_home(None, home), None);
    assert_eq!(child_home(Some((1000, 1000)), None), None);
}
