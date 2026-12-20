//! The failure corpus: bad and hostile clips return typed errors through `probe` and the decoder, never panic.

use video::{ClipBytes, PlaneFrame, VideoDecoder, VideoError, probe};

const CLIP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/intro.ogv");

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
fn parts(clip: &[u8]) -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>) {
    let pages = pages_of(clip);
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

/// A clip with the given identification headers and data pages carrying single packet bytes.
fn synthetic(
    video_ident: &[u8],
    audio_ident: Option<&[u8]>,
    video: &[(u64, &[u8])],
    audio: &[u64],
) -> Vec<u8> {
    let clip = std::fs::read(CLIP).unwrap_or_else(|e| panic!("reading {CLIP}: {e}"));
    let (theora_comment, theora_setup, vorbis_comment, vorbis_setup) = parts(&clip);
    let mut out = page(0x02, 0, 1, 0, &[video_ident]);
    if let Some(audio) = audio_ident {
        out.extend(page(0x02, 0, 2, 0, &[audio]));
    }
    out.extend(page(0x00, 0, 1, 1, &[&theora_comment, &theora_setup]));
    if audio_ident.is_some() {
        out.extend(page(0x00, 0, 2, 1, &[&vorbis_comment, &vorbis_setup]));
    }
    for (i, (granule, data)) in video.iter().enumerate() {
        let last = i + 1 == video.len();
        out.extend(page(u8::from(last) * 4, *granule, 1, 2 + i as u32, &[data]));
    }
    for (i, granule) in audio.iter().enumerate() {
        let last = i + 1 == audio.len();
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

/// The committed clip with its first video data page's packet replaced by `data`.
fn with_first_packet(clip: &[u8], data: &[u8]) -> Vec<u8> {
    let pages = pages_of(clip);
    let video_serial = pages
        .iter()
        .find(|p| p.3.first().is_some_and(|p| p[0] == 0x80))
        .expect("a Theora identification page")
        .2;
    let mut out = Vec::new();
    let mut replaced = false;
    for (flags, granule, serial, packets) in &pages {
        let packets: Vec<Vec<u8>> = packets.clone();
        let is_video_data = *serial == video_serial
            && flags & 0x02 == 0
            && packets.first().is_some_and(|p| p[0] & 0x80 == 0);
        if is_video_data && !replaced {
            replaced = true;
            let refs: Vec<&[u8]> = vec![data];
            out.extend(page(*flags, *granule, *serial, 0, &refs));
            continue;
        }
        let refs: Vec<&[u8]> = packets.iter().map(Vec::as_slice).collect();
        out.extend(page(*flags, *granule, *serial, 0, &refs));
    }
    assert!(replaced);
    out
}

/// A corpus entry: its name, the bytes, the error kinds `probe` may return and the ones the decoder may.
struct Case {
    name: &'static str,
    bytes: Vec<u8>,
    probe: Option<fn(&VideoError) -> bool>,
    decode: fn(&VideoError) -> bool,
}

fn corrupt(e: &VideoError) -> bool {
    matches!(e, VideoError::Corrupt(_))
}

fn container(e: &VideoError) -> bool {
    matches!(e, VideoError::UnsupportedContainer(_))
}

fn codec(e: &VideoError) -> bool {
    matches!(e, VideoError::UnsupportedCodec(_))
}

fn limit(e: &VideoError) -> bool {
    matches!(e, VideoError::LimitExceeded(_))
}

fn corrupt_or_panicked(e: &VideoError) -> bool {
    matches!(e, VideoError::Corrupt(_) | VideoError::Panicked(_))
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
fn the_failure_corpus_returns_typed_errors_and_never_panics() {
    let clip = std::fs::read(CLIP).unwrap_or_else(|e| panic!("reading {CLIP}: {e}"));
    let (theora_comment, theora_setup, vorbis_comment, vorbis_setup) = parts(&clip);
    let mut vorbis_only = page(0x02, 0, 2, 0, &[&vorbis_ident(48_000, 2)]);
    vorbis_only.extend(page(0x00, 0, 2, 1, &[&vorbis_comment, &vorbis_setup]));
    let mut short_ident = ident(320, 180, 24, 1);
    short_ident.truncate(20);
    let mut short_setup = theora_setup.clone();
    short_setup.truncate(short_setup.len() / 2);
    let mut ident_cut = page(0x02, 0, 1, 0, &[&short_ident]);
    ident_cut.extend(page(0x00, 0, 1, 1, &[&theora_comment, &theora_setup]));
    let mut setup_cut = page(0x02, 0, 1, 0, &[&ident(320, 180, 24, 1)]);
    setup_cut.extend(page(0x00, 0, 1, 1, &[&theora_comment, &short_setup]));
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    png.extend_from_slice(&[0u8; 32]);
    let mut mp4 = vec![0, 0, 0, 0x18];
    mp4.extend_from_slice(b"ftypisom");
    let mut body_cut = clip.clone();
    body_cut.truncate(6800);
    let video = ident(320, 180, 24, 1);
    let audio = vorbis_ident(48_000, 2);
    let cases = [
        Case {
            name: "empty",
            bytes: Vec::new(),
            probe: Some(corrupt),
            decode: corrupt,
        },
        Case {
            name: "hello",
            bytes: b"hello".to_vec(),
            probe: Some(corrupt),
            decode: corrupt,
        },
        Case {
            name: "png",
            bytes: png,
            probe: Some(container),
            decode: container,
        },
        Case {
            name: "matroska",
            bytes: vec![0x1a, 0x45, 0xdf, 0xa3, 0x01, 0x02],
            probe: Some(container),
            decode: container,
        },
        Case {
            name: "mp4",
            bytes: mp4,
            probe: Some(container),
            decode: container,
        },
        Case {
            name: "vorbis only",
            bytes: vorbis_only,
            probe: Some(codec),
            decode: codec,
        },
        Case {
            name: "identification header cut",
            bytes: ident_cut,
            probe: Some(corrupt),
            decode: corrupt,
        },
        Case {
            name: "setup header cut",
            bytes: setup_cut,
            probe: Some(corrupt),
            decode: corrupt,
        },
        Case {
            name: "page body cut",
            bytes: body_cut,
            probe: Some(corrupt),
            decode: corrupt,
        },
        Case {
            name: "corrupt theora packet",
            bytes: with_first_packet(&clip, &[0x7f; 200]),
            probe: None,
            decode: corrupt_or_panicked,
        },
        Case {
            name: "zero width",
            bytes: synthetic(
                &ident(0, 180, 24, 1),
                Some(&audio),
                &[(64, b"\x00")],
                &[96_000],
            ),
            probe: Some(corrupt),
            decode: corrupt,
        },
        Case {
            name: "over 1080",
            bytes: synthetic(&ident(1920, 1081, 24, 1), None, &[(64, b"\x00")], &[]),
            probe: Some(limit),
            decode: limit,
        },
        Case {
            name: "zero numerator",
            bytes: synthetic(&ident(320, 180, 0, 1), None, &[(64, b"\x00")], &[]),
            probe: Some(corrupt),
            decode: corrupt,
        },
        Case {
            name: "241 fps",
            bytes: synthetic(&ident(320, 180, 241, 1), None, &[(64, b"\x00")], &[]),
            probe: Some(limit),
            decode: limit,
        },
        Case {
            name: "three channels",
            bytes: synthetic(
                &video,
                Some(&vorbis_ident(48_000, 3)),
                &[(64, b"\x00")],
                &[96_000],
            ),
            probe: Some(codec),
            decode: codec,
        },
        Case {
            name: "zero frames",
            bytes: synthetic(&video, None, &[], &[]),
            probe: Some(corrupt),
            decode: corrupt,
        },
        Case {
            name: "216001 frames",
            bytes: synthetic(&video, None, &[(216_001u64 << 6, b"\x00")], &[]),
            probe: Some(limit),
            decode: corrupt_or_panicked,
        },
    ];
    for case in cases {
        let name = case.name;
        if let Some(want) = case.probe {
            let error = probe(&mut Bytes(case.bytes.clone())).expect_err(name);
            assert!(want(&error), "probe {name}: {error:?}");
        } else {
            probe(&mut Bytes(case.bytes.clone())).expect("probe reads headers only");
        }
        match VideoDecoder::open(Box::new(Bytes(case.bytes.clone()))) {
            Err(error) => assert!((case.decode)(&error), "open {name}: {error:?}"),
            Ok(mut decoder) => {
                let mut out = PlaneFrame::default();
                let error = decoder
                    .frame_planes(0, &mut out)
                    .expect_err("decoding this clip must fail");
                assert!((case.decode)(&error), "frame {name}: {error:?}");
            }
        }
    }
}
