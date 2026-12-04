//! The versioned text form of one game's saved controls overrides.

use super::BindingProfile;

/// The only profile version this build reads and writes.
pub const PROFILE_VERSION: u32 = 1;

/// Why a saved profile could not be read. A rejected profile never reaches an `ActionMap`.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProfileError {
    #[error("corrupt controls profile: {0}")]
    Corrupt(String),
    #[error("unsupported controls profile version {0}")]
    Version(u32),
}

impl Default for BindingProfile {
    /// An empty profile at [`PROFILE_VERSION`]: every action keeps its manifest default.
    fn default() -> Self {
        Self {
            version: PROFILE_VERSION,
            overrides: Default::default(),
        }
    }
}

impl BindingProfile {
    /// Serializes this profile as compact JSON, version field included.
    pub fn encode(&self) -> String {
        serde_json::to_string(self).expect("a binding profile always serializes")
    }

    /// Reads one saved profile. Corrupt JSON, unknown fields, wrong shapes, repeated keys and any
    /// version other than [`PROFILE_VERSION`] are rejected, so a damaged file never half-loads.
    pub fn decode(text: &str) -> Result<Self, ProfileError> {
        let profile: Self =
            serde_json::from_str(text).map_err(|error| ProfileError::Corrupt(error.to_string()))?;
        if profile.version != PROFILE_VERSION {
            return Err(ProfileError::Version(profile.version));
        }
        Ok(profile)
    }
}
