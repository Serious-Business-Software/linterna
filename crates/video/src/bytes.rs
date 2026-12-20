use crate::caps::READ_BUFFER;
use crate::error::VideoError;
use crate::sha256::Sha256;

/// Random-access bytes of one clip, read in bounded chunks and never whole-file. Implementations:
/// `FileBytes` (native and tests), `WebClipBytes` (the web fetch window) and test doubles.
pub trait ClipBytes: std::fmt::Debug + Send {
    /// Total length of the clip in bytes.
    fn len(&self) -> u64;
    /// Whether the clip is empty.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Reads up to `out.len()` bytes at `offset`, short at the end of the clip (0 there), or `Pending` when
    /// the web fetch window does not hold the range yet.
    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError>;
}

impl ClipBytes for Box<dyn ClipBytes> {
    fn len(&self) -> u64 {
        (**self).len()
    }

    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError> {
        (**self).read_at(offset, out)
    }
}

impl ClipBytes for &mut dyn ClipBytes {
    fn len(&self) -> u64 {
        (**self).len()
    }

    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError> {
        (**self).read_at(offset, out)
    }
}

/// Lowercase hex SHA-256 of the whole clip, read in `READ_BUFFER` chunks.
pub fn sha256_bytes(bytes: &mut dyn ClipBytes) -> Result<String, VideoError> {
    let len = bytes.len();
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; READ_BUFFER];
    let mut offset = 0u64;
    while offset < len {
        let want = (len - offset).min(READ_BUFFER as u64) as usize;
        let n = bytes.read_at(offset, &mut buf[..want])?;
        if n == 0 {
            return Err(VideoError::Corrupt(format!(
                "clip ended at byte {offset} of {len}"
            )));
        }
        hasher.update(&buf[..n]);
        offset += n as u64;
    }
    Ok(hasher.hex())
}
