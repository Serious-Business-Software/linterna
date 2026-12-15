//! Agreed match-start parameters, delay policy, host setup and game fingerprint (rollback netcode rules 2, 4, 18).

use crate::{NetError, Roster};
use fixed::StateHash;
use game::Netplay;
use game::launch::LaunchContext;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// Wire and handshake protocol version.
pub const PROTOCOL_VERSION: u16 = 1;
/// Default input delay in ticks (rule 4).
pub const DEFAULT_INPUT_DELAY: u8 = 2;
/// Maximum input delay in ticks (rule 4).
pub const MAX_INPUT_DELAY: u8 = 8;
/// Default prediction window in ticks (rule 2).
pub const DEFAULT_PREDICTION: u8 = 8;
/// Maximum prediction window in ticks (rule 2).
pub const MAX_PREDICTION: u8 = 16;
/// Default checksum interval in ticks (rule 2).
pub const DEFAULT_CHECKSUM_EVERY: u16 = 30;
/// Minimum checksum interval in ticks (rule 2).
pub const MIN_CHECKSUM_EVERY: u16 = 1;
/// Maximum checksum interval in ticks (rule 2).
pub const MAX_CHECKSUM_EVERY: u16 = 600;

/// Deterministic rules fingerprint computed over a fixed input script (rule 18).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fingerprint(pub StateHash);

impl Fingerprint {
    /// Sixteen lowercase hex digits.
    pub fn to_hex(self) -> String {
        self.0.to_hex()
    }

    /// Parses sixteen hex digits into a fingerprint.
    pub fn from_hex(s: &str) -> Option<Fingerprint> {
        StateHash::from_hex(s).map(Fingerprint)
    }
}

impl Serialize for Fingerprint {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0.to_hex())
    }
}

impl<'de> Deserialize<'de> for Fingerprint {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let hex = String::deserialize(deserializer)?;
        Fingerprint::from_hex(&hex)
            .ok_or_else(|| serde::de::Error::custom("fingerprint must be 16 hex digits"))
    }
}

/// How the match host chooses the fixed input delay `D` before tick 0 (rule 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DelayPolicy {
    /// Fixed input delay in ticks (`0..=8`).
    Fixed(u8),
    /// Computed once from the largest pair RTT measured before tick 0.
    Auto,
}

impl Default for DelayPolicy {
    fn default() -> Self {
        DelayPolicy::Fixed(DEFAULT_INPUT_DELAY)
    }
}

/// Parameters the match host supplies when starting a match (rule 2).
pub struct HostSetup {
    pub config: serde_json::Value,
    pub seed: u32,
    pub launch: Option<LaunchContext>,
    pub delay: DelayPolicy,
    pub prediction: u8,
    pub checksum_every: u16,
    /// Player limits enforced by the host (`G::NETPLAY` in production; tests may pass another).
    pub netplay: Netplay,
    /// Source of unpredictable 64-bit values for rejoin tokens (rule 16).
    pub random: Box<dyn FnMut() -> u64>,
}

impl fmt::Debug for HostSetup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostSetup")
            .field("config", &self.config)
            .field("seed", &self.seed)
            .field("launch", &self.launch)
            .field("delay", &self.delay)
            .field("prediction", &self.prediction)
            .field("checksum_every", &self.checksum_every)
            .field("netplay", &self.netplay)
            .field("random", &"<fn>")
            .finish()
    }
}

/// Everything all members agree on before tick 0 (rule 2). Sent reliably by the match host in the start message.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "RawMatchStart")]
pub struct MatchStart {
    pub match_id: u64,
    pub game: String,
    pub config: serde_json::Value,
    pub seed: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch: Option<LaunchContext>,
    pub roster: Roster,
    pub input_delay: u8,
    pub prediction: u8,
    pub checksum_every: u16,
    pub fingerprint: Fingerprint,
    pub protocol: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawMatchStart {
    match_id: u64,
    game: String,
    config: serde_json::Value,
    seed: u32,
    #[serde(default)]
    launch: Option<LaunchContext>,
    roster: Roster,
    input_delay: u8,
    prediction: u8,
    checksum_every: u16,
    fingerprint: Fingerprint,
    protocol: u16,
}

impl TryFrom<RawMatchStart> for MatchStart {
    type Error = NetError;

    fn try_from(raw: RawMatchStart) -> Result<Self, Self::Error> {
        let start = MatchStart {
            match_id: raw.match_id,
            game: raw.game,
            config: raw.config,
            seed: raw.seed,
            launch: raw.launch,
            roster: raw.roster,
            input_delay: raw.input_delay,
            prediction: raw.prediction,
            checksum_every: raw.checksum_every,
            fingerprint: raw.fingerprint,
            protocol: raw.protocol,
        };
        start.validate()?;
        Ok(start)
    }
}

impl MatchStart {
    /// Validates bounds from rules 2 and 4: `input_delay <= 8`, `prediction <= 16`, `input_delay + prediction >= 1`,
    /// `checksum_every` in `1..=600`, and a valid roster.
    pub fn validate(&self) -> Result<(), NetError> {
        self.roster.validate()?;
        if self.input_delay > MAX_INPUT_DELAY {
            return Err(NetError::Config(format!(
                "input_delay {} exceeds maximum {MAX_INPUT_DELAY}",
                self.input_delay
            )));
        }
        if self.prediction > MAX_PREDICTION {
            return Err(NetError::Config(format!(
                "prediction {} exceeds maximum {MAX_PREDICTION}",
                self.prediction
            )));
        }
        if self.input_delay.saturating_add(self.prediction) == 0 {
            return Err(NetError::Config(
                "input_delay + prediction must be at least 1".into(),
            ));
        }
        if !(MIN_CHECKSUM_EVERY..=MAX_CHECKSUM_EVERY).contains(&self.checksum_every) {
            return Err(NetError::Config(format!(
                "checksum_every {} must be in {MIN_CHECKSUM_EVERY}..={MAX_CHECKSUM_EVERY}",
                self.checksum_every
            )));
        }
        Ok(())
    }
}
