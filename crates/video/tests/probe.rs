//! `probe`: headers, the last page granules, the byte length and the SHA-256, without decoding a frame.

use video::{ClipBytes, ClipHeaders, ClipProbe, VideoError, probe, read_headers, sha256};

const CLIP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/intro.ogv");

/// A refused file: its name, the bytes and the error kind expected.
type Refused = (&'static str, Vec<u8>, fn(&VideoError) -> bool);

/// The pages of an Ogg stream: flags, granule, serial and packets.
fn pages_of(bytes: &[u8]) -> Vec<(u8, u64, u32, Vec<Vec<u8>>)> {
    let mut pages = Vec::new();
    let mut at = 0usize;
    while at + 27 <= bytes.len() {
        assert_eq!(&bytes[at..at + 4], b"OggS");
        let segments = usize::from(bytes[at + 26]);
        let lacing = &bytes[at + 27..at + 27 + segments];
        let mut body_at = 27 + segments;
        let mut packets = Vec::new();
        let mut packet = Vec::new();
        for &lace in lacing {
            let n = usize::from(lace);
            packet.extend_from_slice(&bytes[at + body_at..at + body_at + n]);
            body_at += n;
            if lace < 255 {
                packets.push(std::mem::take(&mut packet));
            }
        }
        let mut granule = [0u8; 8];
        granule.copy_from_slice(&bytes[at + 6..at + 14]);
        let mut serial = [0u8; 4];
        serial.copy_from_slice(&bytes[at + 14..at + 18]);
        pages.push((
            bytes[at + 5],
            u64::from_le_bytes(granule),
            u32::from_le_bytes(serial),
            packets,
        ));
        at += body_at;
    }
    assert_eq!(at, bytes.len());
    pages
}

/// An Ogg page over `packets` with a zero checksum.
fn page(flags: u8, granule: u64, serial: u32, seq: u32, packets: &[&[u8]]) -> Vec<u8> {
    let mut lacing = Vec::new();
    let mut body = Vec::new();
    for packet in packets {
        lacing.resize(lacing.len() + packet.len() / 255, 255u8);
        lacing.push((packet.len() % 255) as u8);
        body.extend_from_slice(packet);
    }
    let mut out = vec![0u8; 27];
    out[..4].copy_from_slice(b"OggS");
    out[5] = flags;
    out[6..14].copy_from_slice(&granule.to_le_bytes());
    out[14..18].copy_from_slice(&serial.to_le_bytes());
    out[18..22].copy_from_slice(&seq.to_le_bytes());
    out[26] = lacing.len() as u8;
    out.extend_from_slice(&lacing);
    out.extend_from_slice(&body);
    out
}

/// A Theora identification header for a `picw` x `pich` picture at `frn`/`frd` frames per second.
fn ident(picw: u32, pich: u32, frn: u32, frd: u32) -> Vec<u8> {
    let fmbw = picw.div_ceil(16).max(1) as u16;
    let fmbh = pich.div_ceil(16).max(1) as u16;
    let picy = (u32::from(fmbh) * 16 - pich).min(255) as u8;
    let mut p = vec![0x80];
    p.extend_from_slice(b"theora");
    p.extend_from_slice(&[3, 2, 1]);
    p.extend_from_slice(&fmbw.to_be_bytes());
    p.extend_from_slice(&fmbh.to_be_bytes());
    p.extend_from_slice(&picw.to_be_bytes()[1..]);
    p.extend_from_slice(&pich.to_be_bytes()[1..]);
    p.push(0);
    p.push(picy);
    p.extend_from_slice(&frn.to_be_bytes());
    p.extend_from_slice(&frd.to_be_bytes());
    p.extend_from_slice(&[0, 0, 0]);
    p.extend_from_slice(&[0, 0, 0]);
    p.push(0);
    p.extend_from_slice(&[0, 0, 0]);
    p.extend_from_slice(&((32u16 << 10) | (6 << 5)).to_be_bytes());
    p
}

/// A Vorbis identification header at `rate` Hz and `channels` channels.
fn vorbis_ident(rate: u32, channels: u8) -> Vec<u8> {
    let mut p = vec![0x01];
    p.extend_from_slice(b"vorbis");
    p.extend_from_slice(&0u32.to_le_bytes());
    p.push(channels);
    p.extend_from_slice(&rate.to_le_bytes());
    p.extend_from_slice(&0i32.to_le_bytes());
    p.extend_from_slice(&0i32.to_le_bytes());
    p.extend_from_slice(&0i32.to_le_bytes());
    p.push(0x66);
    p.push(1);
    p
}

/// The comment and setup packets of both streams from the committed clip.
fn parts() -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>) {
    let clip = std::fs::read(CLIP).unwrap_or_else(|e| panic!("reading {CLIP}: {e}"));
    let pages = pages_of(&clip);
    let find = |kind: u8| {
        pages
            .iter()
            .find(|p| p.3.first().and_then(|p| p.first()) == Some(&kind))
            .unwrap_or_else(|| panic!("no page starting with {kind:#x}"))
            .3
            .clone()
    };
    let theora = find(0x81);
    let vorbis = find(0x03);
    (
        theora[0].clone(),
        theora[1].clone(),
        vorbis[0].clone(),
        vorbis[1].clone(),
    )
}

/// A clip with `video` pages and optional `audio` pages after the identification and header pages.
fn clip(
    video_ident: &[u8],
    audio_ident: Option<&[u8]>,
    video_pages: &[u64],
    audio_pages: &[u64],
) -> Vec<u8> {
    let (theora_comment, theora_setup, vorbis_comment, vorbis_setup) = parts();
    let mut out = page(0x02, 0, 1, 0, &[video_ident]);
    if let Some(audio) = audio_ident {
        out.extend(page(0x02, 0, 2, 0, &[audio]));
    }
    out.extend(page(0x00, 0, 1, 1, &[&theora_comment, &theora_setup]));
    if audio_ident.is_some() {
        out.extend(page(0x00, 0, 2, 1, &[&vorbis_comment, &vorbis_setup]));
    }
    for (i, granule) in video_pages.iter().enumerate() {
        let last = i + 1 == video_pages.len();
        out.extend(page(
            u8::from(last) * 4,
            *granule,
            1,
            2 + i as u32,
            &[b"\x00"],
        ));
    }
    for (i, granule) in audio_pages.iter().enumerate() {
        let last = i + 1 == audio_pages.len();
        out.extend(page(
            u8::from(last) * 4,
            *granule,
            2,
            2 + i as u32,
            &[b"\x00"],
        ));
    }
    out
}

/// Clip bytes held in memory.
#[derive(Debug)]
struct Bytes(Vec<u8>);

impl ClipBytes for Bytes {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }

    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError> {
        let start = offset as usize;
        if start >= self.0.len() {
            return Ok(0);
        }
        let n = out.len().min(self.0.len() - start);
        out[..n].copy_from_slice(&self.0[start..start + n]);
        Ok(n)
    }
}

#[test]
fn probe_reads_the_committed_clip() {
    let clip = std::fs::read(CLIP).unwrap_or_else(|e| panic!("reading {CLIP}: {e}"));
    let got = probe(&mut Bytes(clip.clone())).unwrap();
    assert_eq!(
        got,
        ClipProbe {
            width: 320,
            height: 180,
            fps_num: 24,
            fps_den: 1,
            frames: 48,
            audio_rate: 48_000,
            audio_channels: 2,
            audio_frames: 96_000,
            bytes: 25_476,
            sha256: "7e4ccc98840e19bf290c37d70a0969c2fc086b52c30e2ac4ae0b5113d4a6d277".into(),
        }
    );
    assert_eq!(got.sha256, sha256(&clip));
    let headers = read_headers(&mut Bytes(clip)).unwrap();
    assert_eq!(
        headers,
        ClipHeaders {
            width: 320,
            height: 180,
            fps_num: 24,
            fps_den: 1,
            frames: 0,
            audio_rate: 48_000,
            audio_channels: 2,
        },
        "read_headers knows no frame count and read no data pages"
    );
}

#[test]
fn a_silent_clip_has_no_audio_frames() {
    let (theora_comment, theora_setup, _, _) = parts();
    let mut bytes = page(0x02, 0, 1, 0, &[&ident(320, 180, 24, 1)]);
    bytes.extend(page(0x00, 0, 1, 1, &[&theora_comment, &theora_setup]));
    bytes.extend(page(0x04, 64, 1, 2, &[b"\x00"]));
    let digest = sha256(&bytes);
    let got = probe(&mut Bytes(bytes.clone())).unwrap();
    assert_eq!((got.frames, got.audio_frames), (1, 0));
    assert_eq!((got.audio_rate, got.audio_channels), (0, 0));
    assert_eq!(got.bytes, bytes.len() as u64);
    assert_eq!(got.sha256, digest);
    let silent_with_audio_pages = clip(&ident(320, 180, 24, 1), None, &[64, 65], &[]);
    let got = probe(&mut Bytes(silent_with_audio_pages)).unwrap();
    assert_eq!((got.frames, got.audio_frames), (2, 0));
}

#[test]
fn frames_and_audio_frames_come_from_the_last_granules() {
    let file = clip(
        &ident(320, 180, 24, 1),
        Some(&vorbis_ident(48_000, 2)),
        &[64, 65, 1600],
        &[1000, 96_000],
    );
    let got = probe(&mut Bytes(file)).unwrap();
    assert_eq!(
        got.frames, 25,
        "granule 1600 is keyframe 24 of 48 kHz audio"
    );
    assert_eq!(got.audio_frames, 96_000);
    assert_eq!((got.audio_rate, got.audio_channels), (48_000, 2));
    let early = clip(&ident(320, 180, 24, 1), None, &[64, 87], &[]);
    assert_eq!(probe(&mut Bytes(early)).unwrap().frames, 24);
}

#[test]
fn frames_caps_are_refused_in_probe() {
    let huge = 216_001u64 << 6;
    let file = clip(
        &ident(320, 180, 24, 1),
        Some(&vorbis_ident(48_000, 2)),
        &[64, huge],
        &[96_000],
    );
    let error = probe(&mut Bytes(file)).unwrap_err();
    assert!(matches!(error, VideoError::LimitExceeded(_)), "{error:?}");
    assert!(error.to_string().contains("216001"), "{error}");
    assert!(error.to_string().contains("216000"), "{error}");
    let zero = clip(&ident(320, 180, 24, 1), None, &[0], &[]);
    let error = probe(&mut Bytes(zero)).unwrap_err();
    assert!(matches!(error, VideoError::Corrupt(_)), "{error:?}");
    let (theora_comment, theora_setup, _, _) = parts();
    let mut headers_only = page(0x02, 0, 1, 0, &[&ident(320, 180, 24, 1)]);
    headers_only.extend(page(0x00, 0, 1, 1, &[&theora_comment, &theora_setup]));
    let error = probe(&mut Bytes(headers_only)).unwrap_err();
    assert!(matches!(error, VideoError::Corrupt(_)), "{error:?}");
}

#[test]
fn caps_and_bad_containers_fail_through_probe() {
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    png.extend_from_slice(&[0u8; 32]);
    let mut vorbis_only = page(0x02, 0, 2, 0, &[&vorbis_ident(48_000, 2)]);
    let (_, _, vorbis_comment, vorbis_setup) = parts();
    vorbis_only.extend(page(0x00, 0, 2, 1, &[&vorbis_comment, &vorbis_setup]));
    let cases: [Refused; 6] = [
        ("png", png, |e| {
            matches!(e, VideoError::UnsupportedContainer(_))
        }),
        ("vorbis only", vorbis_only, |e| {
            matches!(e, VideoError::UnsupportedCodec(_))
        }),
        (
            "zero width",
            clip(&ident(0, 180, 24, 1), None, &[64], &[]),
            |e| matches!(e, VideoError::Corrupt(_)),
        ),
        (
            "over 1080",
            clip(&ident(1920, 1081, 24, 1), None, &[64], &[]),
            |e| matches!(e, VideoError::LimitExceeded(_)),
        ),
        (
            "three channels",
            clip(
                &ident(320, 180, 24, 1),
                Some(&vorbis_ident(48_000, 3)),
                &[64],
                &[96_000],
            ),
            |e| matches!(e, VideoError::UnsupportedCodec(_)),
        ),
        (
            "ident only",
            page(0x02, 0, 1, 0, &[&ident(320, 180, 24, 1)]),
            |e| matches!(e, VideoError::Corrupt(_)),
        ),
    ];
    for (name, bytes, want) in cases {
        let error = probe(&mut Bytes(bytes)).unwrap_err();
        assert!(want(&error), "{name}: {error:?}");
    }
}
