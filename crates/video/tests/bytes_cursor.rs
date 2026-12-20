use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

use video::{BytesCursor, ClipBytes, FileBytes, MAX_OGG_PAGE_BYTES, READ_BUFFER, VideoError};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_path(tag: &str) -> std::path::PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!("video-bytes-{}-{n}-{tag}", std::process::id()))
}

/// What the test reads back from a `Tape` after the cursor has taken it: the fetch gate and the read records.
#[derive(Debug, Clone)]
struct Gauge {
    gate: Arc<AtomicU64>,
    biggest: Arc<AtomicUsize>,
    calls: Arc<AtomicUsize>,
}

/// Bytes served a few at a time, recording the largest request, with a `Pending` fetch gate.
#[derive(Debug)]
struct Tape {
    data: Vec<u8>,
    step: usize,
    gauge: Gauge,
}

impl Tape {
    fn new(data: Vec<u8>) -> (Tape, Gauge) {
        let gauge = Gauge {
            gate: Arc::new(AtomicU64::new(data.len() as u64)),
            biggest: Arc::new(AtomicUsize::new(0)),
            calls: Arc::new(AtomicUsize::new(0)),
        };
        let tape = Tape {
            data,
            step: usize::MAX,
            gauge: gauge.clone(),
        };
        (tape, gauge)
    }
}

impl ClipBytes for Tape {
    fn len(&self) -> u64 {
        self.data.len() as u64
    }

    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError> {
        self.gauge.calls.fetch_add(1, Ordering::SeqCst);
        self.gauge.biggest.fetch_max(out.len(), Ordering::SeqCst);
        let gate = self.gauge.gate.load(Ordering::SeqCst);
        if offset >= gate {
            return Err(VideoError::Pending(format!("byte {offset}")));
        }
        let start = offset as usize;
        if start >= self.data.len() {
            return Ok(0);
        }
        let n = out
            .len()
            .min(self.step)
            .min(self.data.len() - start)
            .min((gate - offset) as usize);
        out[..n].copy_from_slice(&self.data[start..start + n]);
        Ok(n)
    }
}

/// A syntactically valid Ogg page with a zero checksum: `BytesCursor::next_page` frames pages, it does not
/// verify the CRC.
fn page(flags: u8, granule: u64, serial: u32, seq: u32, body: &[u8]) -> Vec<u8> {
    let mut lacing = vec![255u8; body.len() / 255];
    lacing.push((body.len() % 255) as u8);
    let mut out = Vec::with_capacity(27 + lacing.len() + body.len());
    out.extend_from_slice(b"OggS");
    out.push(0);
    out.push(flags);
    out.extend_from_slice(&granule.to_le_bytes());
    out.extend_from_slice(&serial.to_le_bytes());
    out.extend_from_slice(&seq.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.push(lacing.len() as u8);
    out.extend_from_slice(&lacing);
    out.extend_from_slice(body);
    out
}

#[test]
fn file_bytes_reads_whole_clips_and_short_tails() {
    let path = temp_path("clip.bin");
    let data: Vec<u8> = (0..100u8).collect();
    std::fs::write(&path, &data).unwrap();
    let mut bytes = FileBytes::open(&path).unwrap();
    assert_eq!(bytes.len(), 100);
    assert!(!bytes.is_empty());
    let mut out = [0u8; 32];
    assert_eq!(bytes.read_at(0, &mut out).unwrap(), 32);
    assert_eq!(&out[..], &data[..32]);
    assert_eq!(bytes.read_at(82, &mut out).unwrap(), 18);
    assert_eq!(&out[..18], &data[82..]);
    assert_eq!(bytes.read_at(100, &mut out).unwrap(), 0);
    assert_eq!(bytes.read_at(500, &mut out).unwrap(), 0);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn file_bytes_reports_a_missing_file_and_refuses_an_oversized_one() {
    let path = temp_path("missing.bin");
    let error = FileBytes::open(&path).unwrap_err();
    assert!(
        matches!(&error, VideoError::NotFound(why) if why.contains("missing.bin")),
        "{error:?}"
    );
    let big = temp_path("big.bin");
    let file = std::fs::File::create(&big).unwrap();
    file.set_len((256u64 << 20) + 1).unwrap();
    drop(file);
    let error = FileBytes::open(&big).unwrap_err();
    assert!(matches!(&error, VideoError::LimitExceeded(_)), "{error:?}");
    let _ = std::fs::remove_file(&big);
}

#[test]
fn cursor_reads_short_chunks_and_stays_within_the_read_buffer() {
    let data: Vec<u8> = (0..300u32).map(|i| (i * 7 + 3) as u8).collect();
    let (mut tape, gauge) = Tape::new(data.clone());
    tape.step = 5;
    let mut cursor = BytesCursor::new(tape);
    assert_eq!(cursor.len(), 300);
    assert!(!cursor.is_empty());
    assert_eq!(cursor.position(), 0);
    let mut head = [0u8; 10];
    cursor.read_exact(&mut head).unwrap();
    assert_eq!(&head[..], &data[..10]);
    assert_eq!(cursor.position(), 10);
    let mut short = [0u8; 50];
    let n = cursor.read_some(&mut short).unwrap();
    assert_eq!(n, 5, "a short read returns what the source gave");
    assert_eq!(&short[..5], &data[10..15]);
    assert_eq!(cursor.position(), 15);
    cursor.seek(295).unwrap();
    assert_eq!(cursor.position(), 295);
    assert_eq!(cursor.read_some(&mut short).unwrap(), 5);
    assert_eq!(&short[..5], &data[295..]);
    assert_eq!(cursor.read_some(&mut short).unwrap(), 0);
    assert_eq!(cursor.position(), 300);
    assert!(matches!(
        cursor.read_exact(&mut head),
        Err(VideoError::Corrupt(_))
    ));
    cursor.seek(10_000).unwrap();
    assert_eq!(cursor.position(), 300);
    assert_eq!(cursor.read_some(&mut short).unwrap(), 0);
    assert!(gauge.biggest.load(Ordering::SeqCst) <= READ_BUFFER);
}

#[test]
fn cursor_never_asks_its_source_for_more_than_a_read_buffer() {
    let data: Vec<u8> = (0..200_000u32).map(|i| (i * 13) as u8).collect();
    let (tape, gauge) = Tape::new(data.clone());
    let mut cursor = BytesCursor::new(tape);
    let mut out = vec![0u8; 128];
    for _ in 0..40 {
        assert_eq!(cursor.read_some(&mut out).unwrap(), 128);
    }
    cursor.seek(150_000).unwrap();
    let mut gap = vec![0u8; 1000];
    cursor.read_exact(&mut gap).unwrap();
    assert_eq!(&gap[..], &data[150_000..151_000]);
    assert!(
        gauge.biggest.load(Ordering::SeqCst) <= READ_BUFFER,
        "asked for {} bytes at once",
        gauge.biggest.load(Ordering::SeqCst)
    );
    assert!(gauge.calls.load(Ordering::SeqCst) >= 2);
}

#[test]
fn bounded_reads_hold_at_the_read_buffer_edge() {
    let data = vec![7u8; READ_BUFFER * 2 + 13];
    let (mut tape, gauge) = Tape::new(data.clone());
    tape.step = 1000;
    let mut cursor = BytesCursor::new(tape);
    assert_eq!(cursor.len(), data.len() as u64);
    let mut all = vec![0u8; data.len()];
    cursor.read_exact(&mut all).unwrap();
    assert_eq!(all, data);
    assert_eq!(cursor.position(), data.len() as u64);
    assert!(gauge.biggest.load(Ordering::SeqCst) <= READ_BUFFER);
}

#[test]
fn next_page_frames_pages_and_pending_leaves_the_cursor_unchanged() {
    let one = page(0x02, 0, 11, 0, b"first page body");
    let two = page(0x00, 48, 11, 1, b"second page body");
    let three = page(0x04, 49, 11, 2, b"");
    let mut whole = Vec::new();
    whole.extend_from_slice(&one);
    whole.extend_from_slice(&two);
    whole.extend_from_slice(&three);
    let (tape, gauge) = Tape::new(whole.clone());
    gauge.gate.store((one.len() + 12) as u64, Ordering::SeqCst);
    let mut cursor = BytesCursor::new(tape);
    assert_eq!(cursor.next_page().unwrap(), Some(&one[..]));
    assert_eq!(cursor.position(), one.len() as u64);
    for _ in 0..2 {
        let error = cursor.next_page().unwrap_err();
        assert!(matches!(error, VideoError::Pending(_)), "{error:?}");
        assert_eq!(cursor.position(), one.len() as u64);
    }
    let mut head = vec![0u8; 12];
    cursor.read_exact(&mut head).unwrap();
    assert_eq!(&head[..], &two[..12]);
    cursor.seek(one.len() as u64).unwrap();
    gauge.gate.store(whole.len() as u64, Ordering::SeqCst);
    assert_eq!(cursor.next_page().unwrap(), Some(&two[..]));
    assert_eq!(cursor.position(), (one.len() + two.len()) as u64);
    assert_eq!(cursor.next_page().unwrap(), Some(&three[..]));
    assert_eq!(cursor.position(), whole.len() as u64);
    assert!(cursor.next_page().unwrap().is_none());
}

#[test]
fn a_page_larger_than_the_read_buffer_is_read_whole() {
    let small = page(0x02, 0, 5, 0, &vec![0x11u8; 600]);
    let body = vec![0x5au8; 254 * 255];
    let big = page(0x00, 48, 5, 1, &body);
    assert!(small.len() < READ_BUFFER);
    assert!(small.len() + big.len() > READ_BUFFER);
    assert!(big.len() <= MAX_OGG_PAGE_BYTES);
    let mut whole = Vec::new();
    whole.extend_from_slice(&small);
    whole.extend_from_slice(&big);
    let (tape, gauge) = Tape::new(whole.clone());
    let mut cursor = BytesCursor::new(tape);
    assert_eq!(cursor.next_page().unwrap(), Some(&small[..]));
    assert_eq!(cursor.next_page().unwrap(), Some(&big[..]));
    assert_eq!(cursor.position(), whole.len() as u64);
    assert!(cursor.next_page().unwrap().is_none());
    assert!(gauge.calls.load(Ordering::SeqCst) >= 2);
    assert!(gauge.biggest.load(Ordering::SeqCst) <= READ_BUFFER);
}

#[test]
fn a_bad_capture_pattern_is_corrupt() {
    let body = b"not ogg at all".to_vec();
    let mut cursor = BytesCursor::new(Tape::new(body).0);
    let error = cursor.next_page().unwrap_err();
    assert!(matches!(&error, VideoError::Corrupt(_)), "{error:?}");
    assert_eq!(cursor.position(), 0);
    let mut cursor = BytesCursor::new(Tape::new(b"XOggS".to_vec()).0);
    assert!(matches!(cursor.next_page(), Err(VideoError::Corrupt(_))));
    assert_eq!(cursor.position(), 0);
}

#[test]
fn cursor_and_bytes_are_send() {
    fn assert_send<T: Send>() {}
    assert_send::<BytesCursor<Tape>>();
    assert_send::<Box<dyn ClipBytes>>();
    assert_send::<FileBytes>();
    let mut cursor = BytesCursor::new(Tape::new(page(0x02, 0, 1, 0, b"x")).0);
    let page_len = cursor.next_page().unwrap().map(<[u8]>::len).unwrap();
    assert!(page_len > 27);
}
