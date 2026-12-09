//! Setting up the iOS audio session can block, so it runs off the main thread and reports back (F-156). After a
//! media services reset the policy asks for the session to be set up again, and restarts the stream only once the
//! platform says it is configured.

use audio::{SessionAction, SessionEvent, SessionPolicy};

#[test]
fn a_reset_restarts_the_stream_once_the_session_is_configured_again() {
    let mut policy = SessionPolicy::default();
    assert_eq!(
        policy.handle(SessionEvent::MediaServicesReset),
        Some(SessionAction::Reconfigure)
    );
    assert_eq!(
        policy.handle(SessionEvent::Configured),
        Some(SessionAction::Restart)
    );
    assert_eq!(
        policy.handle(SessionEvent::Configured),
        None,
        "only the reconfigure it answers"
    );
}

#[test]
fn the_first_configuration_at_start_needs_no_restart() {
    let mut policy = SessionPolicy::default();
    assert_eq!(policy.handle(SessionEvent::Configured), None);
}

#[test]
fn a_configuration_finishing_in_the_background_restarts_on_return() {
    let mut policy = SessionPolicy::default();
    policy.handle(SessionEvent::MediaServicesReset);
    policy.handle(SessionEvent::Background);
    assert_eq!(policy.handle(SessionEvent::Configured), None);
    assert_eq!(
        policy.handle(SessionEvent::Foreground),
        Some(SessionAction::Restart)
    );
}
