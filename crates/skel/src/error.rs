//! Errors from loading, validating and binding skeleton data (contract, "Error behavior").

/// Why skeleton data could not be loaded or bound. Nothing in `skel` panics on bad data.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SkelError {
    /// JSON that does not match the `.skel.json` format, at a JSON path.
    #[error("{path}: {reason}")]
    Format { path: String, reason: String },
    /// A rule 5 validation failure, naming the item.
    #[error("{item}: {reason}")]
    Invalid { item: String, reason: String },
    /// An attachment names an image the atlas does not have.
    #[error("attachment {attachment}: no sprite named {name:?}")]
    Sprite { attachment: String, name: String },
    /// A skeleton name the registry cannot resolve (rule 26): none registered, or several and none with the saved
    /// fingerprint.
    #[error("skeleton {name:?}: {reason}")]
    Lookup { name: String, reason: String },
}
