//! Video playback support for Linterna: bounded clip byte sources, the integer tick timeline, Ogg Theora
//! decode, Vorbis audio, RGBA conversion, bounds, provenance and the headless bench.
//!
//! Video is presentation only: nothing here enters `Game::State`, the state hash, replay hashes, saves,
//! netplay or rollback. Every failure is a typed [`VideoError`], and every read is bounded: a clip is
//! streamed in `READ_BUFFER` chunks and never loaded whole.
#![forbid(unsafe_code)]

mod audio;
pub mod bench;
mod bytes;
mod caps;
mod cursor;
mod decoder;
mod demux;
mod error;
mod file_bytes;
mod headers;
mod plane;
mod probe;
mod sha256;
mod store;
mod ycbcr;

pub use audio::AudioDecoder;
pub use bytes::{ClipBytes, sha256_bytes};
pub use caps::*;
pub use cursor::BytesCursor;
pub use decoder::VideoDecoder;
pub use error::VideoError;
pub use file_bytes::FileBytes;
pub use game::video::MAX_VIDEO_FRAMES as MAX_FRAMES;
pub use headers::{ClipHeaders, read_headers};
pub use plane::{ChromaFormat, PlaneFrame};
pub use probe::{ClipProbe, probe};
pub use sha256::sha256;
pub use store::{ClipStore, verify_hash};
pub use ycbcr::rgba;
