use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::bytes::ClipBytes;
use crate::caps::MAX_CLIP_BYTES;
use crate::error::VideoError;

fn io(what: &Path, error: std::io::Error) -> VideoError {
    VideoError::Io(format!("{}: {error}", what.display()))
}

/// A clip file read with `seek` and `read` (std only; the Android copy and the iOS bundle both sit behind
/// this). Files larger than `MAX_CLIP_BYTES` are refused at open.
#[derive(Debug)]
pub struct FileBytes {
    file: File,
    len: u64,
}

impl FileBytes {
    /// Opens `path` for reading, bounded at `MAX_CLIP_BYTES`.
    pub fn open(path: &Path) -> Result<FileBytes, VideoError> {
        let file = File::open(path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => VideoError::NotFound(path.display().to_string()),
            _ => io(path, e),
        })?;
        let len = file.metadata().map_err(|e| io(path, e))?.len();
        if len > MAX_CLIP_BYTES {
            return Err(VideoError::LimitExceeded(format!(
                "{} is {len} bytes, over {MAX_CLIP_BYTES}",
                path.display()
            )));
        }
        Ok(FileBytes { file, len })
    }
}

impl ClipBytes for FileBytes {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError> {
        if out.is_empty() || offset >= self.len {
            return Ok(0);
        }
        let want = (self.len - offset).min(out.len() as u64) as usize;
        self.file
            .seek(SeekFrom::Start(offset))
            .map_err(|e| VideoError::Io(e.to_string()))?;
        let mut done = 0;
        while done < want {
            match self.file.read(&mut out[done..want]) {
                Ok(0) => break,
                Ok(n) => done += n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(VideoError::Io(e.to_string())),
            }
        }
        Ok(done)
    }
}
