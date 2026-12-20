/// Every failure a clip can produce, typed so callers and tests can tell them apart.
#[derive(Debug, thiserror::Error)]
pub enum VideoError {
    /// A read or file error from the byte source.
    #[error("video io: {0}")]
    Io(String),
    /// No root has the clip file.
    #[error("video not found: {0}")]
    NotFound(String),
    /// A clip id with no entry in the game's set.
    #[error("unknown video id {0}")]
    UnknownVideo(u16),
    /// A clip name or path that leaves its root (absolute or `..`).
    #[error("unsafe video path: {0}")]
    UnsafePath(String),
    /// Not an Ogg Theora stream.
    #[error("unsupported video container: {0}")]
    UnsupportedContainer(String),
    /// Ogg, but not Theora video.
    #[error("unsupported video codec: {0}")]
    UnsupportedCodec(String),
    /// A well-formed clip that cannot be read as bytes.
    #[error("corrupt video: {0}")]
    Corrupt(String),
    /// A clip whose bytes do not match the recorded SHA-256.
    #[error("video hash mismatch: {0}")]
    HashMismatch(String),
    /// One of the crate caps was exceeded before any allocation sized from the file.
    #[error("video limit exceeded: {0}")]
    LimitExceeded(String),
    /// The web fetch window does not hold the requested bytes yet.
    #[error("video bytes not fetched yet: {0}")]
    Pending(String),
    /// A third-party decoder call panicked; no panic escapes decode.
    #[error("video decoder panicked: {0}")]
    Panicked(String),
}
