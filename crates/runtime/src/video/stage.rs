//! Packaged clips that cannot be read in place (Android APK assets) are copied into writable storage.

use std::path::{Path, PathBuf};

use game::video::ClipMeta;

use super::VideoError;

/// Makes `dir/<meta.file>` a current copy of the packaged `videos/<meta.file>`, calling `copy(name, dest)` only
/// when the clip is not there or the recorded SHA-256 differs from `meta.sha256`. Returns `dir`.
pub fn stage_clip(
    dir: &Path,
    meta: &ClipMeta,
    copy: impl FnOnce(&str, &Path) -> std::io::Result<()>,
) -> Result<PathBuf, VideoError> {
    let failed = |error: std::io::Error| VideoError::Io(format!("{}: {error}", meta.file));
    let dest = dir.join(meta.file);
    let marker = dir.join(format!("{}.sha256", meta.file));
    let current = dest.is_file()
        && std::fs::read_to_string(&marker).is_ok_and(|recorded| recorded == meta.sha256);
    if current {
        return Ok(dir.to_path_buf());
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(failed)?;
    }
    let part = dir.join(format!("{}.part", meta.file));
    copy(&format!("videos/{}", meta.file), &part)
        .and_then(|()| std::fs::rename(&part, &dest))
        .and_then(|()| std::fs::write(&marker, meta.sha256))
        .map_err(failed)?;
    Ok(dir.to_path_buf())
}

/// Opens a clip found in a videos root (a development folder), or else copies it out of the APK and opens that.
#[cfg(target_os = "android")]
pub(super) struct ApkOpener;

#[cfg(target_os = "android")]
impl super::BytesOpener for ApkOpener {
    fn open(
        &self,
        meta: &ClipMeta,
        root: Option<&Path>,
        expected_len: u64,
    ) -> Result<Box<dyn super::ClipBytes>, VideoError> {
        if root.is_some() {
            return super::FileOpener.open(meta, root, expected_len);
        }
        let dir = android_native::app::internal_data_dir()
            .ok_or_else(|| VideoError::NotFound(meta.file.to_string()))?
            .join("videos");
        let dir = stage_clip(&dir, meta, android_native::assets::copy_asset)?;
        super::FileOpener.open(meta, Some(&dir), expected_len)
    }
}
