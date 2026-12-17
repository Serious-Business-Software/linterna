//! Moment links: a recorded run and a tick to open it at, carried in a URL fragment
//! (`docs/superpowers/specs/2026-12-17-moment-links-and-rewind-design.md`).
//!
//! `moment=1&tick=<u32>&end=<16 hex>&run=<base64url DEFLATE>` holds the run itself; `..&file=<reference>` names a
//! file holding it. Every limit is checked before the work it guards, so a hostile link costs at most a few
//! megabytes and never panics.

mod b64;

/// The longest link fragment written or read.
pub const MAX_LINK_CHARS: usize = 8000;
/// The most bytes an inline run inflates to.
pub const MAX_RUN_BYTES: usize = 4 << 20;
/// The largest referenced file read.
pub const MAX_FILE_BYTES: usize = 16 << 20;
/// The most ticks a run may hold (an hour at 60 ticks a second).
pub const MAX_RUN_TICKS: u32 = 216_000;
/// The longest file reference.
pub const MAX_REFERENCE_CHARS: usize = 160;

/// Why a link, run or reference was refused.
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
pub enum MomentError {
    #[error("not a moment link of a version this player reads")]
    Version,
    #[error("malformed moment: {0}")]
    Malformed(String),
    #[error("the {what} is larger than {limit}")]
    TooLarge { what: &'static str, limit: usize },
    #[error("this run carries a saved profile, which never goes into a link")]
    PersonalData,
    #[error("bad replay reference: {0}")]
    Reference(String),
    #[error("tick {tick} is past the end of the run at tick {last}")]
    PastEnd { tick: u32, last: u32 },
    #[error("{0}")]
    Unsupported(String),
    #[error("{0}")]
    Session(String),
}

fn malformed(why: impl Into<String>) -> MomentError {
    MomentError::Malformed(why.into())
}

/// DEFLATE then base64url: the `run` value of a link for `bytes`.
pub fn pack(bytes: &[u8]) -> String {
    b64::encode(&miniz_oxide::deflate::compress_to_vec(bytes, 9))
}

/// The bytes of a `run` value, refusing anything that inflates past [`MAX_RUN_BYTES`].
pub fn unpack(text: &str) -> Result<Vec<u8>, MomentError> {
    let deflated = b64::decode(text).ok_or_else(|| malformed("run is not base64url"))?;
    miniz_oxide::inflate::decompress_to_vec_with_limit(&deflated, MAX_RUN_BYTES).map_err(
        |e| match e.status {
            miniz_oxide::inflate::TINFLStatus::HasMoreOutput => MomentError::TooLarge {
                what: "inflated run",
                limit: MAX_RUN_BYTES,
            },
            _ => malformed("run is not valid DEFLATE"),
        },
    )
}
