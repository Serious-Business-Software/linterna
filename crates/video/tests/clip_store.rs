use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use video::{ClipBytes, ClipStore, MAX_OPEN_CLIPS, VideoError, sha256, verify_hash};

/// A clip whose bytes are a fixed pattern, recording how often it was read.
#[derive(Debug)]
struct Chunk {
    data: Vec<u8>,
    reads: Arc<AtomicUsize>,
}

/// A clip over `data` and the counter of how often it has been read.
fn chunk(data: Vec<u8>) -> (Box<dyn ClipBytes>, Arc<AtomicUsize>) {
    let reads = Arc::new(AtomicUsize::new(0));
    let chunk = Chunk {
        data,
        reads: reads.clone(),
    };
    (Box::new(chunk), reads)
}

impl ClipBytes for Chunk {
    fn len(&self) -> u64 {
        self.data.len() as u64
    }

    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        let start = offset as usize;
        if start >= self.data.len() {
            return Ok(0);
        }
        let n = out.len().min(self.data.len() - start);
        out[..n].copy_from_slice(&self.data[start..start + n]);
        Ok(n)
    }
}

/// Bytes whose reads come up `Pending` past a fetch gate.
#[derive(Debug)]
struct Gated {
    data: Vec<u8>,
    gate: u64,
}

impl ClipBytes for Gated {
    fn len(&self) -> u64 {
        self.data.len() as u64
    }

    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError> {
        if offset >= self.gate {
            return Err(VideoError::Pending(format!("byte {offset}")));
        }
        let start = offset as usize;
        if start >= self.data.len() {
            return Ok(0);
        }
        let n = out
            .len()
            .min(self.data.len() - start)
            .min((self.gate - offset) as usize);
        out[..n].copy_from_slice(&self.data[start..start + n]);
        Ok(n)
    }
}

fn read_all(bytes: &mut dyn ClipBytes) -> Vec<u8> {
    let mut out = vec![0u8; bytes.len() as usize];
    let mut done = 0;
    while done < out.len() {
        let n = bytes.read_at(done as u64, &mut out[done..]).unwrap();
        assert!(n > 0);
        done += n;
    }
    out
}

#[test]
fn a_full_store_closes_the_least_recently_used_clip() {
    let mut store = ClipStore::new(2);
    assert!(store.is_empty());
    assert_eq!(store.len(), 0);
    let (one, reads_one) = chunk(vec![1u8; 10]);
    let (two, _) = chunk(vec![2u8; 20]);
    let (three, _) = chunk(vec![3u8; 30]);
    assert!(store.insert(1, one).is_none());
    assert!(store.insert(2, two).is_none());
    assert_eq!(store.len(), 2);
    assert_eq!(read_all(store.get_mut(1).unwrap()), vec![1u8; 10]);
    assert_eq!(reads_one.load(Ordering::SeqCst), 1);
    let evicted = store.insert(3, three).expect("the store was full");
    assert_eq!(evicted.len(), 20, "clip 2 was the least recently used");
    assert_eq!(store.len(), 2);
    assert!(store.get_mut(2).is_none());
    assert_eq!(read_all(store.get_mut(1).unwrap()), vec![1u8; 10]);
    assert_eq!(read_all(store.get_mut(3).unwrap()), vec![3u8; 30]);
    assert_eq!(reads_one.load(Ordering::SeqCst), 2);
}

#[test]
fn a_repeated_key_replaces_the_clip_and_returns_the_old_one() {
    let mut store = ClipStore::new(2);
    let (old, _) = chunk(vec![7u8; 5]);
    let (new, _) = chunk(vec![8u8; 6]);
    let (other, _) = chunk(vec![9u8; 7]);
    assert!(store.insert(4, old).is_none());
    assert!(store.insert(5, other).is_none());
    let replaced = store.insert(4, new).expect("the old clip at key 4");
    assert_eq!(replaced.len(), 5);
    assert_eq!(store.len(), 2);
    assert_eq!(read_all(store.get_mut(4).unwrap()), vec![8u8; 6]);
    assert_eq!(read_all(store.get_mut(5).unwrap()), vec![9u8; 7]);
}

#[test]
fn remove_frees_a_slot_and_missing_keys_are_none() {
    let mut store = ClipStore::new(4);
    let (clip, _) = chunk(vec![1u8; 3]);
    assert!(store.remove(1).is_none());
    assert!(store.insert(1, clip).is_none());
    assert_eq!(store.len(), 1);
    let removed = store.remove(1).expect("the stored clip");
    assert_eq!(removed.len(), 3);
    assert!(store.is_empty());
    assert!(store.get_mut(1).is_none());
    assert!(store.remove(1).is_none());
}

#[test]
fn the_store_holds_at_most_max_open_clips() {
    let mut store = ClipStore::new(MAX_OPEN_CLIPS);
    for key in 0..MAX_OPEN_CLIPS as u16 {
        let (clip, _) = chunk(vec![key as u8; 4]);
        assert!(store.insert(key, clip).is_none(), "slot {key} was free");
    }
    assert_eq!(store.len(), MAX_OPEN_CLIPS);
    let (extra, _) = chunk(vec![99u8; 4]);
    let evicted = store.insert(99, extra).expect("the store was full");
    assert_eq!(evicted.len(), 4);
    assert_eq!(store.len(), MAX_OPEN_CLIPS);
    assert!(store.get_mut(0).is_none(), "clip 0 was the oldest");
    assert!(store.get_mut(99).is_some());
}

#[test]
fn a_zero_cap_store_keeps_nothing() {
    let mut store = ClipStore::new(0);
    let (clip, _) = chunk(vec![5u8; 8]);
    let refused = store.insert(1, clip).expect("nothing can be stored");
    assert_eq!(refused.len(), 8);
    assert!(store.is_empty());
    assert!(store.get_mut(1).is_none());
}

#[test]
fn verify_hash_accepts_the_recorded_digest_and_refuses_another() {
    let data: Vec<u8> = (0..5000u32).map(|i| (i * 29 + 1) as u8).collect();
    let digest = sha256(&data);
    let (mut clip, reads) = chunk(data.clone());
    verify_hash(&mut *clip, &digest).unwrap();
    assert!(reads.load(Ordering::SeqCst) >= 1);
    let (mut clip, _) = chunk(data.clone());
    let error = verify_hash(&mut *clip, &"0".repeat(64)).unwrap_err();
    assert!(
        matches!(&error, VideoError::HashMismatch(why) if why.contains(&digest)),
        "{error:?}"
    );
    let (mut clip, _) = chunk(data);
    let error = verify_hash(&mut *clip, "not hex at all").unwrap_err();
    assert!(matches!(&error, VideoError::HashMismatch(_)), "{error:?}");
}

#[test]
fn verify_hash_passes_a_pending_read_through() {
    let mut gated = Gated {
        data: vec![3u8; 200],
        gate: 50,
    };
    let digest = sha256(&gated.data);
    let error = verify_hash(&mut gated, &digest).unwrap_err();
    assert!(
        matches!(&error, VideoError::Pending(why) if why.contains("byte 50")),
        "{error:?}"
    );
}
