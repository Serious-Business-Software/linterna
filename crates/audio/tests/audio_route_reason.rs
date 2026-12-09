//! iOS reports a route change with an `AVAudioSessionRouteChangeReason` number (F-147); the session policy needs to
//! know which of them move the output.

use audio::RouteChange;

#[test]
fn apples_route_change_reasons_map_to_route_changes() {
    assert_eq!(RouteChange::from_apple_reason(1), RouteChange::NewDevice);
    assert_eq!(
        RouteChange::from_apple_reason(2),
        RouteChange::OldDeviceUnavailable
    );
    assert_eq!(
        RouteChange::from_apple_reason(3),
        RouteChange::CategoryChange
    );
    assert_eq!(
        RouteChange::from_apple_reason(8),
        RouteChange::ConfigurationChange
    );
    for other in [0, 4, 5, 6, 7, 9, usize::MAX] {
        assert_eq!(
            RouteChange::from_apple_reason(other),
            RouteChange::Other,
            "{other}"
        );
    }
}
