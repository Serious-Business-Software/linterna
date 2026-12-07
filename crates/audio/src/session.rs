//! What to do when the platform's audio session changes (F-146). On iOS the system stops an app's audio for a
//! call, Siri or an alarm, moves the output when headphones come and go, and can reset its media services; the
//! platform layer reports those as `SessionEvent`s and carries out the `SessionAction`s this policy returns.

/// Why the output route changed, from `AVAudioSessionRouteChangeReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteChange {
    /// Headphones or another output appeared.
    NewDevice,
    /// The output in use went away, such as unplugged headphones.
    OldDeviceUnavailable,
    /// The route's configuration, such as its sample rate, changed.
    ConfigurationChange,
    /// The session's category changed.
    CategoryChange,
    /// Any other reason.
    Other,
}

impl RouteChange {
    /// From an `AVAudioSessionRouteChangeReason` value: 1 new device, 2 old device unavailable, 3 category change,
    /// 8 route configuration change, and anything else (override, wake from sleep, no suitable route) as other.
    pub fn from_apple_reason(reason: usize) -> RouteChange {
        match reason {
            1 => RouteChange::NewDevice,
            2 => RouteChange::OldDeviceUnavailable,
            3 => RouteChange::CategoryChange,
            8 => RouteChange::ConfigurationChange,
            _ => RouteChange::Other,
        }
    }
}

/// A change to the app or its audio session, as reported by the platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionEvent {
    /// Another audio user (a call, Siri, an alarm) took the audio hardware.
    InterruptionBegan,
    /// The interruption ended. The game resumes whatever the system's resume hint says: its audio mixes with other
    /// apps, so it never takes anything away from them.
    InterruptionEnded,
    RouteChanged(RouteChange),
    /// The system's media services restarted, and every audio object and setting is lost.
    MediaServicesReset,
    /// Whether another app's audio is playing that game music should give way to.
    OtherAudio(bool),
    Background,
    Foreground,
}

/// What the platform layer should do. `Reconfigure` includes a restart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SessionAction {
    /// Open the output stream again.
    Restart,
    /// Set the session's category up again, activate it and open the output stream again.
    Reconfigure,
    /// Silence the music bus (true) or give it back its volume (false).
    SilenceMusic(bool),
}

/// Turns session events into actions. A restart asked for while the app is in the background waits for the
/// foreground, where the stream can start, and an interruption with no end report restarts there too.
#[derive(Debug, Default)]
pub struct SessionPolicy {
    background: bool,
    interrupted: bool,
    pending: Option<SessionAction>,
}

impl SessionPolicy {
    pub fn handle(&mut self, event: SessionEvent) -> Option<SessionAction> {
        match event {
            SessionEvent::InterruptionBegan => {
                self.interrupted = true;
                None
            }
            SessionEvent::InterruptionEnded => {
                self.interrupted = false;
                self.want(SessionAction::Restart)
            }
            SessionEvent::RouteChanged(
                RouteChange::NewDevice
                | RouteChange::OldDeviceUnavailable
                | RouteChange::ConfigurationChange,
            ) => self.want(SessionAction::Restart),
            SessionEvent::RouteChanged(_) => None,
            SessionEvent::MediaServicesReset => self.want(SessionAction::Reconfigure),
            SessionEvent::OtherAudio(playing) => Some(SessionAction::SilenceMusic(playing)),
            SessionEvent::Background => {
                self.background = true;
                None
            }
            SessionEvent::Foreground => {
                self.background = false;
                if std::mem::take(&mut self.interrupted) {
                    self.want(SessionAction::Restart)
                } else {
                    self.pending.take()
                }
            }
        }
    }

    fn want(&mut self, action: SessionAction) -> Option<SessionAction> {
        let action = self.pending.take().map_or(action, |p| p.max(action));
        if self.background {
            self.pending = Some(action);
            None
        } else {
            Some(action)
        }
    }
}
