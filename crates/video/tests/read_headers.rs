//! `read_headers`: the Theora and Vorbis header pages, the caps they carry and the container rules.

use video::{ClipBytes, ClipHeaders, VideoError, read_headers};

const CLIP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/intro.ogv");

/// A refused file: its name, the bytes and the error kind expected.
type Refused = (&'static str, Vec<u8>, fn(&VideoError) -> bool);

/// One Ogg page as the tests build and read it: serial, flags, granule position and packets.
struct Page {
    flags: u8,
    granule: u64,
    packets: Vec<Vec<u8>>,
}

/// The pages of an Ogg stream, walking the lacing tables.
fn pages_of(bytes: &[u8]) -> Vec<Page> {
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
        pages.push(Page {
            flags: bytes[at + 5],
            granule: u64::from_le_bytes(granule),
            packets,
        });
        at += body_at;
    }
    assert_eq!(at, bytes.len());
    pages
}

/// An Ogg page over `packets` with a zero checksum: the reader frames the page structure, not the CRC.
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

/// A Theora identification header for a `picw` x `pich` picture at `frn`/`frd` frames per second and pixel
/// format `pf` (0 is 4:2:0, 2 is 4:2:2, 3 is 4:4:4), top-aligned in its coded frame.
fn ident(picw: u32, pich: u32, frn: u32, frd: u32, pf: u8) -> Vec<u8> {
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
    let packed: u16 = (32 << 10) | (6 << 5) | (u16::from(pf) << 3);
    p.extend_from_slice(&packed.to_be_bytes());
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

/// The comment and setup header packets of both streams, taken from the committed clip.
struct Parts {
    theora: (Vec<u8>, Vec<u8>),
    vorbis: (Vec<u8>, Vec<u8>),
}

fn parts() -> Parts {
    let clip = std::fs::read(CLIP).unwrap_or_else(|e| panic!("reading {CLIP}: {e}"));
    let pages = pages_of(&clip);
    let find = |kind: u8| {
        pages
            .iter()
            .find(|p| p.packets.first().and_then(|p| p.first()) == Some(&kind))
            .unwrap_or_else(|| panic!("no page starting with {kind:#x}"))
            .packets
            .clone()
    };
    let theora = find(0x81);
    let vorbis = find(0x03);
    assert_eq!(theora.len(), 2);
    assert_eq!(vorbis.len(), 2);
    Parts {
        theora: (theora[0].clone(), theora[1].clone()),
        vorbis: (vorbis[0].clone(), vorbis[1].clone()),
    }
}

/// A clip with the given identification headers and the committed clip's comment and setup headers.
fn clip(video: &[u8], audio: Option<&[u8]>, parts: &Parts) -> Vec<u8> {
    let mut out = page(0x02, 0, 1, 0, &[video]);
    if let Some(audio) = audio {
        out.extend(page(0x02, 0, 2, 0, &[audio]));
    }
    out.extend(page(0x00, 0, 1, 1, &[&parts.theora.0, &parts.theora.1]));
    if audio.is_some() {
        out.extend(page(0x00, 0, 2, 1, &[&parts.vorbis.0, &parts.vorbis.1]));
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

/// Clip bytes whose reads fail at or past `limit`, like a window that has not fetched the data pages.
#[derive(Debug)]
struct Before {
    data: Vec<u8>,
    limit: u64,
}

impl ClipBytes for Before {
    fn len(&self) -> u64 {
        self.data.len() as u64
    }

    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Result<usize, VideoError> {
        if offset >= self.limit {
            return Err(VideoError::Io(format!(
                "read at {offset} is past the header pages"
            )));
        }
        let start = offset as usize;
        if start >= self.data.len() {
            return Ok(0);
        }
        let n = out
            .len()
            .min(self.data.len() - start)
            .min((self.limit - offset) as usize);
        out[..n].copy_from_slice(&self.data[start..start + n]);
        Ok(n)
    }
}

fn headers(bytes: &mut dyn ClipBytes) -> Result<ClipHeaders, VideoError> {
    read_headers(bytes)
}

#[test]
fn the_committed_clip_headers_come_from_the_header_pages() {
    let clip = std::fs::read(CLIP).unwrap_or_else(|e| panic!("reading {CLIP}: {e}"));
    let got = headers(&mut Bytes(clip)).unwrap();
    assert_eq!(
        got,
        ClipHeaders {
            width: 320,
            height: 180,
            fps_num: 24,
            fps_den: 1,
            frames: 0,
            audio_rate: 48_000,
            audio_channels: 2,
        },
        "width, height, rate and channels, and frames 0 because the header pages carry no frame count"
    );
}

#[test]
fn read_headers_stops_at_the_header_pages() {
    let clip = std::fs::read(CLIP).unwrap_or_else(|e| panic!("reading {CLIP}: {e}"));
    let pages = pages_of(&clip);
    let data_at: usize = {
        let mut at = 0usize;
        let mut first_data = None;
        for p in &pages {
            if p.flags & 0x02 == 0 && p.granule != 0 && first_data.is_none() {
                first_data = Some(at);
            }
            at += page_len_of(&clip, at);
        }
        first_data.expect("the clip has data pages")
    };
    let mut before = Before {
        data: clip.clone(),
        limit: data_at as u64,
    };
    let got = headers(&mut before).unwrap();
    assert_eq!(got.width, 320);
    assert_eq!(got.audio_rate, 48_000);
    let mut early = Before {
        data: clip,
        limit: 200,
    };
    let error = headers(&mut early).unwrap_err();
    assert!(matches!(&error, VideoError::Io(_)), "{error:?}");
}

/// The length of the page that starts at `at` in `clip`.
fn page_len_of(clip: &[u8], at: usize) -> usize {
    let segments = usize::from(clip[at + 26]);
    let body: usize = clip[at + 27..at + 27 + segments]
        .iter()
        .map(|&l| usize::from(l))
        .sum();
    27 + segments + body
}

#[test]
fn every_subsampling_is_accepted() {
    let parts = parts();
    for pf in [0u8, 2, 3] {
        let bytes = clip(
            &ident(320, 180, 24, 1, pf),
            Some(&vorbis_ident(48_000, 2)),
            &parts,
        );
        let got = headers(&mut Bytes(bytes)).unwrap();
        assert_eq!(
            (got.width, got.height, got.fps_num, got.audio_rate),
            (320, 180, 24, 48_000)
        );
    }
    let silent = clip(&ident(320, 180, 24, 1, 0), None, &parts);
    let got = headers(&mut Bytes(silent)).unwrap();
    assert_eq!((got.audio_rate, got.audio_channels), (0, 0));
}

#[test]
fn vorbis_only_and_broken_streams_are_refused() {
    let parts = parts();
    let mut vorbis_only = page(0x02, 0, 2, 0, &[&vorbis_ident(48_000, 2)]);
    vorbis_only.extend(page(0x00, 0, 2, 1, &[&parts.vorbis.0, &parts.vorbis.1]));
    let ident_only = page(0x02, 0, 1, 0, &[&ident(320, 180, 24, 1, 0)]);
    let mut comment_only = page(0x02, 0, 1, 0, &[&ident(320, 180, 24, 1, 0)]);
    comment_only.extend(page(0x00, 0, 1, 1, &[&parts.theora.0]));
    let mut short_ident = ident(320, 180, 24, 1, 0);
    short_ident.truncate(20);
    let mut cut_ident = page(0x02, 0, 1, 0, &[&short_ident]);
    cut_ident.extend(page(0x00, 0, 1, 1, &[&parts.theora.0, &parts.theora.1]));
    let mut short_setup = parts.theora.1.clone();
    short_setup.truncate(short_setup.len() / 2);
    let mut cut_setup = page(0x02, 0, 1, 0, &[&ident(320, 180, 24, 1, 0)]);
    cut_setup.extend(page(0x00, 0, 1, 1, &[&parts.theora.0, &short_setup]));
    let cases: [Refused; 7] = [
        ("vorbis only", vorbis_only, |e| {
            matches!(e, VideoError::UnsupportedCodec(_))
        }),
        (
            "flac stream",
            page(0x02, 0, 9, 0, &[b"\x7fFLAC\x01\x00"]),
            |e| matches!(e, VideoError::UnsupportedCodec(_)),
        ),
        ("text", b"hello theora".to_vec(), |e| {
            matches!(e, VideoError::Corrupt(_))
        }),
        ("empty", Vec::new(), |e| matches!(e, VideoError::Corrupt(_))),
        ("ident only", ident_only, |e| {
            matches!(e, VideoError::Corrupt(_))
        }),
        ("comment only", comment_only, |e| {
            matches!(e, VideoError::Corrupt(_))
        }),
        ("setup cut short", cut_setup, |e| {
            matches!(e, VideoError::Corrupt(_))
        }),
    ];
    for (name, bytes, want) in cases {
        let error = headers(&mut Bytes(bytes)).unwrap_err();
        assert!(want(&error), "{name}: {error:?}");
    }
    let error = headers(&mut Bytes(cut_ident)).unwrap_err();
    assert!(matches!(error, VideoError::Corrupt(_)), "{error:?}");
}
