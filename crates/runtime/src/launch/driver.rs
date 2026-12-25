//! The profile, seeds and capabilities a live host keeps across sessions (E4 rules 6 to 8 and 13).

use super::ProfileStore;
use game::Game;
use game::launch::{Capabilities, HostProfile, LaunchContext, LocalDate, SavedSlot};

/// The largest profile written, in bytes of JSON (1 MiB). A larger one still reaches the next context.
pub const MAX_PROFILE_BYTES: usize = 1 << 20;

/// What a host reads from the device.
pub trait HostClock {
    /// The device's local date now, or `None` where it cannot tell.
    fn today(&mut self) -> Option<LocalDate>;
    /// A fresh unpredictable number, for session seeds.
    fn entropy(&mut self) -> u32;
    /// Seconds since 1970 UTC on the wall clock, which keeps counting while the device sleeps.
    fn wall_secs(&mut self) -> i64;
}

/// A clock a test sets by hand. `entropy` returns `next_entropy` and then adds one to it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScriptedClock {
    pub today: Option<LocalDate>,
    pub wall: i64,
    pub next_entropy: u32,
}

impl HostClock for ScriptedClock {
    fn today(&mut self) -> Option<LocalDate> {
        self.today
    }

    fn entropy(&mut self) -> u32 {
        let value = self.next_entropy;
        self.next_entropy = value.wrapping_add(1);
        value
    }

    fn wall_secs(&mut self) -> i64 {
        self.wall
    }
}

/// How each new session's seed is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeedPolicy {
    /// Every session gets this seed.
    Fixed(u32),
    /// Every session gets a fresh seed from [`HostClock::entropy`].
    Entropy,
}

/// Why profiles are not being written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Saving {
    On,
    /// No store on this host.
    NoStore,
    /// The unreadable save could not be moved aside.
    AsideFailed,
    /// The store could not be read; `saved` once the game saved a profile built without it.
    LoadFailed {
        saved: bool,
    },
}

/// Lists the game's filled save slots for each new session's `LaunchContext::saves` (`SaveHook::lister`).
pub type SlotLister = Box<dyn FnMut() -> Result<Vec<SavedSlot>, String> + Send>;

/// The profile, seeds and capabilities a live host keeps across sessions.
pub struct LaunchDriver<S, C> {
    store: Option<S>,
    clock: C,
    read_profile: fn(serde_json::Value) -> Result<serde_json::Value, String>,
    profile: Option<serde_json::Value>,
    saving: Saving,
    pending_write: bool,
    capabilities: Capabilities,
    seeds: SeedPolicy,
    saves: Option<SlotLister>,
    warnings: Vec<String>,
}

impl<S: ProfileStore, C: HostClock> LaunchDriver<S, C> {
    /// Loads `G`'s profile from `store` for live play (rule 6) and returns any warning.
    pub fn live<G: Game>(
        store: Option<S>,
        clock: C,
        capabilities: Capabilities,
        seeds: SeedPolicy,
    ) -> (Self, Option<String>) {
        let mut driver = LaunchDriver {
            saving: if store.is_some() {
                Saving::On
            } else {
                Saving::NoStore
            },
            store,
            clock,
            read_profile: G::read_profile,
            profile: None,
            pending_write: false,
            capabilities,
            seeds,
            saves: None,
            warnings: Vec::new(),
        };
        if driver.store.is_some() {
            driver.load();
        } else {
            driver.warn("no place to keep the profile; it will not be saved".into());
        }
        let warning = (!driver.warnings.is_empty()).then(|| driver.take_warnings().join("; "));
        (driver, warning)
    }

    fn warn(&mut self, warning: String) {
        self.warnings.push(warning);
    }

    /// Reads the store; on an unreadable save, sets it aside.
    fn load(&mut self) {
        let Some(store) = self.store.as_mut() else {
            return;
        };
        let text = match store.load() {
            Ok(None) => Ok(None),
            Ok(Some(text)) => text.map(Some),
            Err(why) => {
                self.saving = Saving::LoadFailed { saved: false };
                self.warn(format!(
                    "profile not loaded ({why}); not saving it this time"
                ));
                return;
            }
        };
        let read = self.read_profile;
        let profile = text.and_then(|text| {
            let Some(text) = text else { return Ok(None) };
            let value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            match value {
                serde_json::Value::Null => Ok(None),
                value => read(value).map(|v| Some(v).filter(|v| !v.is_null())),
            }
        });
        self.saving = Saving::On;
        match profile {
            Ok(profile) => self.profile = profile,
            Err(why) => match store.set_aside() {
                Ok(()) => self.warn(format!("profile unreadable ({why}); set aside")),
                Err(e) => {
                    self.saving = Saving::AsideFailed;
                    self.warn(format!(
                        "profile unreadable ({why}) and not set aside ({e}); not saving it"
                    ));
                }
            },
        }
    }

    /// The seed and context for the next session with `entry`. Retries a failed load (until the game has saved
    /// since) and a failed write first.
    pub fn next_launch(&mut self, entry: u32) -> (u32, LaunchContext) {
        let seed = match self.seeds {
            SeedPolicy::Fixed(seed) => seed,
            SeedPolicy::Entropy => self.clock.entropy(),
        };
        let context = LaunchContext {
            date: self.clock.today(),
            capabilities: self.capabilities,
            entry,
            ..LaunchContext::default()
        };
        (seed, self.renew(context))
    }

    /// `context` with the latest profile and the save slots as they are now, for a session that starts again. Retries
    /// as [`LaunchDriver::next_launch`] does.
    pub fn renew(&mut self, context: LaunchContext) -> LaunchContext {
        if self.saving == (Saving::LoadFailed { saved: false }) {
            self.load();
        }
        if self.pending_write
            && let Some(profile) = self.profile.clone()
        {
            self.write(&profile);
        }
        LaunchContext {
            profile: self.profile.clone(),
            saves: self.list_saves(),
            ..context
        }
    }

    /// Lists the game's save slots in every later session's context (`LaunchContext::saves`), read when each
    /// session starts. Without a lister the list is empty.
    pub fn set_saves(&mut self, lister: SlotLister) {
        self.saves = Some(lister);
    }

    fn list_saves(&mut self) -> Vec<SavedSlot> {
        let Some(list) = self.saves.as_mut() else {
            return Vec::new();
        };
        list().unwrap_or_else(|why| {
            self.warn(format!(
                "save slots not read ({why}); the game is told there are none"
            ));
            Vec::new()
        })
    }

    /// Takes the profile a tick asked to save (rule 7): it becomes the latest profile and is written while saving
    /// is on. `None` and `null` change nothing.
    pub fn save_profile(&mut self, profile: Option<serde_json::Value>) {
        let Some(profile) = profile.filter(|p| !p.is_null()) else {
            return;
        };
        if self.saving == (Saving::LoadFailed { saved: false }) {
            self.saving = Saving::LoadFailed { saved: true };
            self.warn("the profile was saved while the stored one could not be read; not saving this visit".into());
        }
        self.write(&profile);
        self.profile = Some(profile);
    }

    fn write(&mut self, profile: &serde_json::Value) {
        let (Saving::On, Some(store)) = (self.saving, self.store.as_mut()) else {
            return;
        };
        let text = profile.to_string();
        if text.len() > MAX_PROFILE_BYTES {
            self.pending_write = false;
            self.warn(format!(
                "profile of {} bytes is over the limit; not saved",
                text.len()
            ));
            return;
        }
        let saved = store.save(&text);
        self.pending_write = saved.is_err();
        if let Err(why) = saved {
            self.warn(format!("profile not saved ({why}); trying again later"));
        }
    }

    /// The latest profile.
    pub fn profile(&self) -> Option<&serde_json::Value> {
        self.profile.as_ref()
    }

    /// What this host knows of the profile, for a save being loaded (`Game::adopt_profile`): the latest profile,
    /// `Unknown` when there is none because the stored one could not be read or set aside, and `Empty` otherwise.
    pub fn host_profile(&self) -> HostProfile<'_> {
        match (&self.profile, &self.saving) {
            (Some(profile), _) => HostProfile::Latest(profile),
            (None, Saving::LoadFailed { .. } | Saving::AsideFailed) => HostProfile::Unknown,
            (None, Saving::On | Saving::NoStore) => HostProfile::Empty,
        }
    }

    /// The clock, for the session's date and background checks.
    pub fn clock_mut(&mut self) -> &mut C {
        &mut self.clock
    }

    /// The store, if any.
    pub fn store(&self) -> Option<&S> {
        self.store.as_ref()
    }

    /// The game could not start from the latest profile (`why`): it is dropped, and the stored copy is set aside
    /// so no later save replaces it. If the set-aside fails, saving turns off.
    pub fn reject_profile(&mut self, why: &str) {
        self.profile = None;
        self.pending_write = false;
        let Some(store) = self.store.as_mut().filter(|_| self.saving == Saving::On) else {
            self.warn(format!(
                "the game could not start from its profile ({why}); starting without it"
            ));
            return;
        };
        match store.set_aside() {
            Ok(()) => self.warn(format!(
                "the game could not start from its profile ({why}); set aside"
            )),
            Err(e) => {
                self.saving = Saving::AsideFailed;
                self.warn(format!(
                    "the game could not start from its profile ({why}) and it was not set aside ({e}); not saving it"
                ));
            }
        }
    }

    /// The store, if any, to change (tests inject failures through it).
    pub fn store_mut(&mut self) -> Option<&mut S> {
        self.store.as_mut()
    }

    /// Warnings since the last call, oldest first.
    pub fn take_warnings(&mut self) -> Vec<String> {
        std::mem::take(&mut self.warnings)
    }
}
