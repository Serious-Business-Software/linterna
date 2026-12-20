use video::{
    ClipBytes, FRAME_CACHE, MAX_ACTIVE_CLIPS, MAX_AUDIO_CHANNELS, MAX_AUDIO_RATE,
    MAX_CAPTION_BYTES, MAX_CAPTION_CUES, MAX_CLIP_BYTES, MAX_FPS, MAX_FRAMES, MAX_HEIGHT,
    MAX_OGG_PAGE_BYTES, MAX_OPEN_CLIPS, MAX_PIXELS, MAX_WIDTH, MIN_AUDIO_RATE, READ_BUFFER,
    VideoError, sha256, sha256_bytes,
};

/// Bytes served a few at a time, so the streaming hash sees short reads and records the largest request.
#[derive(Debug)]
struct Dribble {
    data: Vec<u8>,
    step: usize,
    biggest: usize,
}

impl ClipBytes for Dribble {
    fn len(&self) -> u64 {
        self.data.len() as u64
    }

    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError> {
        self.biggest = self.biggest.max(out.len());
        let start = offset as usize;
        if start >= self.data.len() {
            return Ok(0);
        }
        let n = self.step.min(out.len()).min(self.data.len() - start);
        out[..n].copy_from_slice(&self.data[start..start + n]);
        Ok(n)
    }
}

/// Bytes whose reads come up `Pending` past a fetch gate, like the web window.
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
            return Err(VideoError::Pending(format!("byte {offset} is not fetched")));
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

/// A source that claims more bytes than it can read.
#[derive(Debug)]
struct Lying {
    data: Vec<u8>,
    claim: u64,
}

impl ClipBytes for Lying {
    fn len(&self) -> u64 {
        self.claim
    }

    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError> {
        let start = offset as usize;
        if start >= self.data.len() {
            return Ok(0);
        }
        let n = out.len().min(self.data.len() - start);
        out[..n].copy_from_slice(&self.data[start..start + n]);
        Ok(n)
    }
}

#[test]
fn sha256_matches_the_fips_180_4_vectors() {
    assert_eq!(
        sha256(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    assert_eq!(
        sha256(
            b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu"
        ),
        "cf5b16a778af8380036ce59e7b0492370b249b11e8f07a51afac45037afee9d1"
    );
    let million = vec![b'a'; 1_000_000];
    assert_eq!(
        sha256(&million),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
}

#[test]
fn streaming_hash_matches_one_shot_and_stays_bounded() {
    let data: Vec<u8> = (0..200_000u32).map(|i| (i * 31 + 7) as u8).collect();
    let mut dribble = Dribble {
        data: data.clone(),
        step: 7,
        biggest: 0,
    };
    assert_eq!(sha256_bytes(&mut dribble).unwrap(), sha256(&data));
    assert!(
        dribble.biggest <= READ_BUFFER,
        "asked for {} bytes at once",
        dribble.biggest
    );
    assert_eq!(dribble.data.len(), data.len());
}

#[test]
fn a_pending_read_stops_the_hash_without_a_wrong_digest() {
    let mut gated = Gated {
        data: vec![1u8; 64],
        gate: 8,
    };
    let error = sha256_bytes(&mut gated).unwrap_err();
    assert!(
        matches!(&error, VideoError::Pending(why) if why.contains("byte 8")),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        "video bytes not fetched yet: byte 8 is not fetched"
    );
}

#[test]
fn a_source_shorter_than_it_claims_is_corrupt() {
    let mut lying = Lying {
        data: vec![9u8; 10],
        claim: 100,
    };
    let error = sha256_bytes(&mut lying).unwrap_err();
    assert!(
        matches!(&error, VideoError::Corrupt(why) if why.contains("ended at byte 10 of 100")),
        "{error:?}"
    );
}

#[test]
fn caps_have_their_contract_values() {
    assert_eq!(MAX_CLIP_BYTES, 256 << 20);
    assert_eq!(MAX_WIDTH, 1920);
    assert_eq!(MAX_HEIGHT, 1080);
    assert_eq!(MAX_PIXELS, 2_073_600);
    assert_eq!(MAX_FRAMES, 216_000);
    assert_eq!(MAX_FPS, 240);
    assert_eq!(MIN_AUDIO_RATE, 8_000);
    assert_eq!(MAX_AUDIO_RATE, 192_000);
    assert_eq!(MAX_AUDIO_CHANNELS, 2);
    assert_eq!(MAX_CAPTION_CUES, 512);
    assert_eq!(MAX_CAPTION_BYTES, 200);
    assert_eq!(MAX_OPEN_CLIPS, 4);
    assert_eq!(FRAME_CACHE, 3);
    assert_eq!(MAX_ACTIVE_CLIPS, 2);
    assert_eq!(READ_BUFFER, 65_536);
    assert_eq!(MAX_OGG_PAGE_BYTES, 65_307);
    assert_eq!(MAX_OGG_PAGE_BYTES, 27 + 255 + 255 * 255);
}

#[test]
fn every_error_displays_its_kind_and_message() {
    let shown = [
        (VideoError::Io("disk".into()), "video io: disk"),
        (
            VideoError::NotFound("intro.ogv".into()),
            "video not found: intro.ogv",
        ),
        (VideoError::UnknownVideo(3), "unknown video id 3"),
        (
            VideoError::UnsafePath("../x".into()),
            "unsafe video path: ../x",
        ),
        (
            VideoError::UnsupportedContainer("PNG".into()),
            "unsupported video container: PNG",
        ),
        (
            VideoError::UnsupportedCodec("VP9".into()),
            "unsupported video codec: VP9",
        ),
        (
            VideoError::Corrupt("short page".into()),
            "corrupt video: short page",
        ),
        (
            VideoError::HashMismatch("expected 00".into()),
            "video hash mismatch: expected 00",
        ),
        (
            VideoError::LimitExceeded("1080p".into()),
            "video limit exceeded: 1080p",
        ),
        (
            VideoError::Pending("page 2".into()),
            "video bytes not fetched yet: page 2",
        ),
        (
            VideoError::Panicked("decoder".into()),
            "video decoder panicked: decoder",
        ),
    ];
    for (error, text) in shown {
        assert_eq!(error.to_string(), text);
    }
    fn assert_error<T: std::error::Error + Send + Sync + 'static>() {}
    assert_error::<VideoError>();
}
