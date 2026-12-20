//! The container rules and the header caps: what `read_headers` refuses and how each refusal names its limit.

use video::{ClipBytes, VideoError, read_headers};

const CLIP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/intro.ogv");

/// A refused file: its name, the bytes, the error kind expected and a word the message must name.
type Refused = (&'static str, Vec<u8>, fn(&VideoError) -> bool, &'static str);

/// The pages of an Ogg stream, walking the lacing tables.
fn pages_of(bytes: &[u8]) -> Vec<(u8, u64, Vec<Vec<u8>>)> {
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
        pages.push((bytes[at + 5], u64::from_le_bytes(granule), packets));
        at += body_at;
    }
    assert_eq!(at, bytes.len());
    pages
}

/// An Ogg page over `packets` with a zero checksum: the reader frames the page structure, not the CRC.
fn page(flags: u8, serial: u32, seq: u32, packets: &[&[u8]]) -> Vec<u8> {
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
    out[14..18].copy_from_slice(&serial.to_le_bytes());
    out[18..22].copy_from_slice(&seq.to_le_bytes());
    out[26] = lacing.len() as u8;
    out.extend_from_slice(&lacing);
    out.extend_from_slice(&body);
    out
}

/// A Theora identification header for a `picw` x `pich` picture at `frn`/`frd` frames per second, top-aligned
/// in its coded frame.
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

/// The comment and setup packets of both streams, taken from the committed clip.
fn parts() -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>) {
    let clip = std::fs::read(CLIP).unwrap_or_else(|e| panic!("reading {CLIP}: {e}"));
    let pages = pages_of(&clip);
    let find = |kind: u8| {
        pages
            .iter()
            .find(|p| p.2.first().and_then(|p| p.first()) == Some(&kind))
            .unwrap_or_else(|| panic!("no page starting with {kind:#x}"))
            .2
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

/// A clip with the given identification headers and the committed clip's comment and setup headers.
fn clip(video: &[u8], audio: Option<&[u8]>) -> Vec<u8> {
    let (theora_comment, theora_setup, vorbis_comment, vorbis_setup) = parts();
    let mut out = page(0x02, 1, 0, &[video]);
    if let Some(audio) = audio {
        out.extend(page(0x02, 2, 0, &[audio]));
    }
    out.extend(page(0x00, 1, 1, &[&theora_comment, &theora_setup]));
    if audio.is_some() {
        out.extend(page(0x00, 2, 1, &[&vorbis_comment, &vorbis_setup]));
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
fn other_containers_are_refused_by_name() {
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    png.extend_from_slice(&[0u8; 32]);
    let mut mp4 = vec![0, 0, 0, 0x18];
    mp4.extend_from_slice(b"ftypisom");
    let cases: [Refused; 6] = [
        (
            "png",
            png,
            |e| matches!(e, VideoError::UnsupportedContainer(m) if m == "PNG"),
            "PNG",
        ),
        (
            "matroska",
            vec![0x1a, 0x45, 0xdf, 0xa3, 0x01, 0x02, 0x03],
            |e| matches!(e, VideoError::UnsupportedContainer(m) if m == "Matroska"),
            "Matroska",
        ),
        (
            "mp4",
            mp4,
            |e| matches!(e, VideoError::UnsupportedContainer(m) if m == "MP4"),
            "MP4",
        ),
        (
            "riff",
            b"RIFF\x00\x00\x00\x00WAVE".to_vec(),
            |e| matches!(e, VideoError::UnsupportedContainer(m) if m == "RIFF"),
            "RIFF",
        ),
        (
            "text",
            b"hello theora".to_vec(),
            |e| matches!(e, VideoError::Corrupt(_)),
            "no Ogg capture pattern",
        ),
        (
            "empty",
            Vec::new(),
            |e| matches!(e, VideoError::Corrupt(_)),
            "no Ogg capture pattern",
        ),
    ];
    for (name, bytes, want, needle) in cases {
        let error = read_headers(&mut Bytes(bytes)).unwrap_err();
        assert!(want(&error), "{name}: {error:?}");
        assert!(error.to_string().contains(needle), "{name}: {error}");
    }
}

#[test]
fn dimension_and_rate_caps_name_the_limit() {
    let audio = vorbis_ident(48_000, 2);
    let cases: [Refused; 8] = [
        (
            "over 1080",
            ident(1920, 1081, 24, 1),
            |e| matches!(e, VideoError::LimitExceeded(_)),
            "1080",
        ),
        (
            "zero width",
            ident(0, 180, 24, 1),
            |e| matches!(e, VideoError::Corrupt(_)),
            "0x180",
        ),
        (
            "zero height",
            ident(320, 0, 24, 1),
            |e| matches!(e, VideoError::Corrupt(_)),
            "320x0",
        ),
        (
            "over 240 fps",
            ident(320, 180, 241, 1),
            |e| matches!(e, VideoError::LimitExceeded(_)),
            "240",
        ),
        (
            "under 1 fps",
            ident(320, 180, 1, 1_000_000),
            |e| matches!(e, VideoError::LimitExceeded(_)),
            "1 fps",
        ),
        (
            "denominator over 1000000",
            ident(320, 180, 1_000_001, 1_000_001),
            |e| matches!(e, VideoError::LimitExceeded(_)),
            "1000000",
        ),
        (
            "zero numerator",
            ident(320, 180, 0, 1),
            |e| matches!(e, VideoError::Corrupt(_)),
            "Numerator",
        ),
        (
            "zero denominator",
            ident(320, 180, 24, 0),
            |e| matches!(e, VideoError::Corrupt(_)),
            "Denominator",
        ),
    ];
    for (name, video, want, needle) in cases {
        let error = read_headers(&mut Bytes(clip(&video, Some(&audio)))).unwrap_err();
        assert!(want(&error), "{name}: {error:?}");
        assert!(error.to_string().contains(needle), "{name}: {error}");
    }
}

#[test]
fn audio_caps_are_refused_with_the_limit_named() {
    let video = ident(320, 180, 24, 1);
    let mut bad_version = vorbis_ident(48_000, 2);
    bad_version[7] = 1;
    let mut no_framing = vorbis_ident(48_000, 2);
    no_framing[29] = 0;
    let cases: [Refused; 5] = [
        (
            "zero rate",
            vorbis_ident(0, 2),
            |e| matches!(e, VideoError::UnsupportedCodec(_)),
            "0 Hz",
        ),
        (
            "high rate",
            vorbis_ident(200_000, 2),
            |e| matches!(e, VideoError::UnsupportedCodec(_)),
            "200000",
        ),
        (
            "three channels",
            vorbis_ident(48_000, 3),
            |e| matches!(e, VideoError::UnsupportedCodec(_)),
            "3 Vorbis channels",
        ),
        (
            "version 1",
            bad_version,
            |e| matches!(e, VideoError::UnsupportedCodec(_)),
            "Vorbis version 1",
        ),
        (
            "framing bit",
            no_framing,
            |e| matches!(e, VideoError::Corrupt(_)),
            "framing bit",
        ),
    ];
    for (name, audio, want, needle) in cases {
        let error = read_headers(&mut Bytes(clip(&video, Some(&audio)))).unwrap_err();
        assert!(want(&error), "{name}: {error:?}");
        assert!(error.to_string().contains(needle), "{name}: {error}");
    }
}

#[test]
fn a_misplaced_header_packet_is_corrupt() {
    let (theora_comment, theora_setup, _, _) = parts();
    let mut swapped = page(0x02, 1, 0, &[&ident(320, 180, 24, 1)]);
    swapped.extend(page(0x00, 1, 1, &[&theora_setup, &theora_comment]));
    let error = read_headers(&mut Bytes(swapped)).unwrap_err();
    assert!(
        matches!(&error, VideoError::Corrupt(why) if why.contains("Theora comment")),
        "{error:?}"
    );
}
