//! How hot the device is and whether it is saving power, the same on every platform. It is presentation: it may
//! change how a frame is drawn and how often, never a tick, a hash or a replay.

/// How hot the device says it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Heat {
    /// Normal, or a device that does not say.
    #[default]
    Cool,
    /// Warmer than normal, with nothing to do about it yet.
    Warm,
    /// The device is slowing down or about to.
    Hot,
    /// The device has to cool down.
    Critical,
}

impl Heat {
    /// Apple's `NSProcessInfoThermalState`: nominal, fair, serious, critical.
    pub fn from_apple(state: isize) -> Heat {
        match state {
            1 => Heat::Warm,
            2 => Heat::Hot,
            3 => Heat::Critical,
            _ => Heat::Cool,
        }
    }

    /// Android's `PowerManager.THERMAL_STATUS_*`. Moderate is already `Hot`: the next one, severe, is where Android
    /// says the player largely feels it.
    pub fn from_android(status: i32) -> Heat {
        match status {
            1 => Heat::Warm,
            2 => Heat::Hot,
            3.. => Heat::Critical,
            _ => Heat::Cool,
        }
    }

    /// `cool`, `warm`, `hot` or `critical`.
    pub fn name(self) -> &'static str {
        match self {
            Heat::Cool => "cool",
            Heat::Warm => "warm",
            Heat::Hot => "hot",
            Heat::Critical => "critical",
        }
    }

    /// The heat with this [`name`](Heat::name).
    pub fn named(name: &str) -> Option<Heat> {
        [Heat::Cool, Heat::Warm, Heat::Hot, Heat::Critical]
            .into_iter()
            .find(|heat| heat.name() == name)
    }
}

/// What the device says about heat and power.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PowerState {
    pub heat: Heat,
    /// Low Power Mode on an iPhone, battery saver on Android.
    pub saving: bool,
}

/// Where the state comes from: one adapter for each platform.
pub trait PowerSource {
    fn read(&mut self) -> PowerState;
}

/// A platform that says nothing: always cool, never saving.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoPower;

impl PowerSource for NoPower {
    fn read(&mut self) -> PowerState {
        PowerState::default()
    }
}

/// A state that never changes, for trying what a game does when hot.
#[derive(Clone, Copy, Debug)]
pub struct PretendPower(pub PowerState);

impl PretendPower {
    /// What `LINTERNA_HEAT` (a [`Heat::name`]) and `LINTERNA_LOW_POWER` (`1`) ask for; `None` when neither is set.
    pub fn from_env(get: impl Fn(&str) -> Option<String>) -> Option<PretendPower> {
        let heat = get("LINTERNA_HEAT").and_then(|name| Heat::named(&name));
        let saving = get("LINTERNA_LOW_POWER").is_some_and(|v| v == "1");
        (heat.is_some() || saving).then(|| {
            PretendPower(PowerState {
                heat: heat.unwrap_or_default(),
                saving,
            })
        })
    }
}

impl PowerSource for PretendPower {
    fn read(&mut self) -> PowerState {
        self.0
    }
}

/// This device's source.
pub fn device() -> Box<dyn PowerSource> {
    if let Some(pretend) = PretendPower::from_env(|key| std::env::var(key).ok()) {
        return Box::new(pretend);
    }
    #[cfg(target_os = "ios")]
    return Box::new(ApplePower);
    #[cfg(target_os = "android")]
    return Box::new(AndroidPower);
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    Box::new(NoPower)
}

/// `ProcessInfo` on an iPhone or iPad.
#[cfg(target_os = "ios")]
struct ApplePower;

#[cfg(target_os = "ios")]
impl PowerSource for ApplePower {
    fn read(&mut self) -> PowerState {
        PowerState {
            heat: Heat::from_apple(ios_native::power::thermal_state()),
            saving: ios_native::power::low_power_mode(),
        }
    }
}

/// `PowerManager` on Android.
#[cfg(target_os = "android")]
struct AndroidPower;

#[cfg(target_os = "android")]
impl PowerSource for AndroidPower {
    fn read(&mut self) -> PowerState {
        let (thermal, saving) = android_native::power::read().unwrap_or_default();
        PowerState {
            heat: Heat::from_android(thermal),
            saving,
        }
    }
}

/// How often a device is asked.
const EVERY_NS: u64 = 1_000_000_000;

/// The device's state, asked for once a second.
pub struct PowerWatch {
    source: Box<dyn PowerSource>,
    since_ns: u64,
    state: PowerState,
}

impl PowerWatch {
    pub fn new(mut source: Box<dyn PowerSource>) -> PowerWatch {
        let state = source.read();
        PowerWatch {
            source,
            since_ns: 0,
            state,
        }
    }

    /// Counts a frame's time and gives the state, read again when a second has passed.
    pub fn advance(&mut self, elapsed_ns: u64) -> PowerState {
        self.since_ns = self.since_ns.saturating_add(elapsed_ns);
        if self.since_ns >= EVERY_NS {
            return self.read_now();
        }
        self.state
    }

    /// Asks the device now, as when the app comes back to the screen.
    pub fn read_now(&mut self) -> PowerState {
        self.since_ns = 0;
        self.state = self.source.read();
        self.state
    }

    pub fn state(&self) -> PowerState {
        self.state
    }
}
