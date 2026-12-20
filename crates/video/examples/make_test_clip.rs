//! Generates `crates/samples/videos/intro.ogv`, the committed video test clip: 2 s, 24 fps, 320x180, 48
//! display frames of Ogg Theora 4:2:0 and 48 kHz stereo Vorbis. The picture is eight colour bars, a black strip
//! with the frame number in six binary slots and a bright block that moves with the frame; the sound is an
//! 880 Hz beep over the first 0.25 s of each second. The bytes are the same on every run; `--check` regenerates
//! the clip in memory and compares its SHA-256 with the committed file:
//!
//! ```text
//! cargo run -p video --example make_test_clip -- crates/samples/videos/intro.ogv
//! cargo run -p video --example make_test_clip -- --check
//! ```

use std::io::Cursor;
use std::num::{NonZeroU8, NonZeroU32};
use std::path::PathBuf;

use ogg::reading::PacketReader;
use ogg::{PacketWriteEndInfo, PacketWriter};
use oxideav_core::{CodecId, Encoder as _, Frame, VideoFrame, VideoPlane};
use oxideav_theora::{PixelFormat, THEORA_CODEC_ID, TheoraEncoder, TheoraIdentHeader};
use vorbis_enc::{BitrateManagementStrategy, EncoderBuilder};

type Error = Box<dyn std::error::Error>;
type Packets = Vec<Vec<u8>>;

const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;
const FRAMES: u32 = 48;
const FPS: u32 = 24;
const KEYFRAME_INTERVAL: u32 = 24;
const QI: u8 = 30;
const RATE: u32 = 48_000;
const AUDIO_FRAMES: usize = 96_000;
const BEEP_FRAMES: usize = 12_000;
const THEORA_SERIAL: u32 = 0x7468_656f;
const VORBIS_SERIAL: u32 = 0x766f_7262;

/// The 75% BT.601 colour bars, left to right, as limited-range Y, Cb and Cr.
#[rustfmt::skip]
const BARS: [(u8, u8, u8); 8] = [
    (235, 128, 128), (210, 16, 146), (170, 166, 16), (145, 54, 34),
    (106, 202, 222), (81, 90, 240), (41, 240, 110), (16, 128, 128),
];
const WHITE: (u8, u8, u8) = (235, 128, 128);
const GREY: (u8, u8, u8) = (70, 128, 128);
const BLACK: (u8, u8, u8) = (16, 128, 128);

/// One display frame as top-down Y, Cb and Cr planes. Every rectangle edge is even, so each 2x2 chroma
/// sample sees one colour.
fn picture(frame: u32) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let (w, h) = (WIDTH as usize, HEIGHT as usize);
    let mut px = vec![BLACK; w * h];
    for y in 0..h {
        for x in 0..w {
            px[y * w + x] = BARS[x / (w / BARS.len())];
        }
    }
    let mut fill = |x: usize, y: usize, fw: usize, fh: usize, colour: (u8, u8, u8)| {
        for row in y..y + fh {
            px[row * w + x..row * w + x + fw].fill(colour);
        }
    };
    fill(0, 0, w, 24, BLACK);
    for bit in 0..6 {
        let on = (frame >> bit) & 1 == 1;
        let colour = if on { WHITE } else { GREY };
        fill(8 + 18 * bit as usize, 4, 16, 16, colour);
    }
    fill(0, 150, w, 24, BLACK);
    fill(4 + 6 * frame as usize, 150, 24, 24, WHITE);
    let (mut u, mut v) = (Vec::with_capacity(w * h / 4), Vec::with_capacity(w * h / 4));
    for row in px.chunks(w).step_by(2) {
        for pair in row.chunks(2) {
            u.push(pair[0].1);
            v.push(pair[0].2);
        }
    }
    (px.iter().map(|p| p.0).collect(), u, v)
}

/// The sound track: an 880 Hz sine at amplitude 0.5 over the first 0.25 s of each second, on both channels.
fn sound() -> Vec<f32> {
    (0..AUDIO_FRAMES)
        .map(|i| match i % (RATE as usize) < BEEP_FRAMES {
            true => 0.5 * (std::f32::consts::TAU * 880.0 * i as f32 / RATE as f32).sin(),
            false => 0.0,
        })
        .collect()
}

struct Video {
    ident: TheoraIdentHeader,
    headers: Packets,
    frames: Packets,
}

/// Encodes the picture with `oxideav-theora`: three header packets, then one packet per display frame.
fn theora() -> Result<Video, Error> {
    let ident = TheoraIdentHeader::for_picture(WIDTH, HEIGHT, PixelFormat::Yuv420, FPS, 1)?;
    let mut encoder = TheoraEncoder::with_default_setup_keyframe_interval(
        CodecId::new(THEORA_CODEC_ID),
        ident.clone(),
        QI,
        KEYFRAME_INTERVAL,
    )?;
    for frame in 0..FRAMES {
        let (y, cb, cr) = picture(frame);
        let plane = |stride: u32, data: Vec<u8>| VideoPlane {
            stride: stride as usize,
            data,
        };
        let video = VideoFrame {
            pts: Some(i64::from(frame)),
            planes: vec![plane(WIDTH, y), plane(WIDTH / 2, cb), plane(WIDTH / 2, cr)],
        };
        encoder.send_frame(&Frame::Video(video))?;
    }
    encoder.flush()?;
    let (mut headers, mut frames) = (Vec::new(), Vec::new());
    while let Ok(packet) = encoder.receive_packet() {
        if packet.flags.header {
            headers.push(packet.data);
        } else {
            frames.push(packet.data);
        }
    }
    if headers.len() != 3 || frames.len() != FRAMES as usize {
        return Err(format!("{} headers, {} frames", headers.len(), frames.len()).into());
    }
    Ok(Video {
        ident,
        headers,
        frames,
    })
}

/// One Ogg page of the sound track: its packets and the granule position `vorbis-enc` gave the page.
struct Page {
    packets: Packets,
    granule: u64,
}

/// Encodes the sound track with `vorbis-enc` into a complete Ogg file and groups its packets back into the
/// pages `vorbis-enc` wrote, so every page keeps its own granule position when the clip is muxed.
fn vorbis() -> Result<Vec<Page>, Error> {
    let mut encoder = EncoderBuilder::new(
        NonZeroU32::new(RATE).ok_or("zero rate")?,
        NonZeroU8::new(2).ok_or("zero channels")?,
        Vec::new(),
    )
    .bitrate_management_strategy(BitrateManagementStrategy::QualityVbr {
        target_quality: 0.05,
    })
    .stream_serial(VORBIS_SERIAL as i32)
    .comment_tag("TITLE", "Linterna test clip")
    .comment_tag("LICENSE", "CC0-1.0")
    .build()?;
    let sound = sound();
    encoder.encode_audio_block([&sound[..], &sound[..]])?;
    let mut reader = PacketReader::new(Cursor::new(encoder.finish()?));
    let (mut pages, mut packets) = (Vec::new(), Vec::new());
    while let Some(packet) = reader.read_packet()? {
        let (first, last, granule) = (
            packet.first_in_page(),
            packet.last_in_page() || packet.last_in_stream(),
            packet.absgp_page(),
        );
        if !first && packets.is_empty() && !pages.is_empty() {
            return Err("a vorbis packet spans two pages".into());
        }
        packets.push(packet.data);
        if last {
            pages.push(Page {
                packets: std::mem::take(&mut packets),
                granule,
            });
        }
    }
    if pages.len() < 3 || pages[0].packets.len() != 1 || pages[1].packets.len() != 2 {
        return Err("vorbis headers are not two pages (one and two packets)".into());
    }
    Ok(pages)
}

/// Writes one page's packets so the page keeps `granule` and, when `end_stream`, ends the logical stream.
fn write_page(
    writer: &mut PacketWriter<&mut Vec<u8>>,
    serial: u32,
    packets: &[Vec<u8>],
    granule: u64,
    end_stream: bool,
) -> Result<(), Error> {
    let count = packets.len();
    for (i, data) in packets.iter().enumerate() {
        let info = match (i + 1 == count, end_stream) {
            (false, _) => PacketWriteEndInfo::NormalPacket,
            (true, false) => PacketWriteEndInfo::EndPage,
            (true, true) => PacketWriteEndInfo::EndStream,
        };
        writer.write_packet(data.clone(), serial, info, granule)?;
    }
    Ok(())
}

/// The whole clip: identification pages for both streams, their other headers, then one Theora page per frame
/// interleaved with the Vorbis pages as they fall in time.
fn build() -> Result<Vec<u8>, Error> {
    let video = theora()?;
    let audio = vorbis()?;
    let mut out = Vec::new();
    let mut writer = PacketWriter::new(&mut out);
    // Both streams open with their identification header on its own page, and every beginning-of-stream page
    // comes before any other page; then the remaining headers of each stream.
    write_page(&mut writer, THEORA_SERIAL, &video.headers[..1], 0, false)?;
    write_page(&mut writer, VORBIS_SERIAL, &audio[0].packets, 0, false)?;
    write_page(&mut writer, THEORA_SERIAL, &video.headers[1..], 0, false)?;
    write_page(&mut writer, VORBIS_SERIAL, &audio[1].packets, 0, false)?;
    let (pages, mut next) = (&audio[2..], 0usize);
    for (frame, packet) in video.frames.iter().enumerate() {
        let keyframe = frame as u32 - frame as u32 % KEYFRAME_INTERVAL;
        let granule = video
            .ident
            .granule_position_for_frame(frame as u64, u64::from(keyframe))?;
        let last_frame = frame + 1 == video.frames.len();
        let frame_packets = std::slice::from_ref(packet);
        write_page(
            &mut writer,
            THEORA_SERIAL,
            frame_packets,
            granule,
            last_frame,
        )?;
        let time = frame as u64 * u64::from(RATE) / u64::from(FPS);
        while next < pages.len() {
            let last = next + 1 == pages.len();
            if !last && !last_frame && pages[next].granule > time {
                break;
            }
            write_page(
                &mut writer,
                VORBIS_SERIAL,
                &pages[next].packets,
                pages[next].granule,
                last,
            )?;
            next += 1;
        }
    }
    while next < pages.len() {
        let last = next + 1 == pages.len();
        write_page(
            &mut writer,
            VORBIS_SERIAL,
            &pages[next].packets,
            pages[next].granule,
            last,
        )?;
        next += 1;
    }
    Ok(out)
}

fn main() -> Result<(), Error> {
    let clip = build()?;
    let digest = video::sha256(&clip);
    let committed = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../samples/videos/intro.ogv");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = if args.len() == 1 && args[0] == "--check" {
        let on_disk = std::fs::read(&committed)?;
        if on_disk != clip {
            eprintln!(
                "{}: committed {} ({} bytes), regenerated {digest} ({} bytes)",
                committed.display(),
                video::sha256(&on_disk),
                on_disk.len(),
                clip.len()
            );
            std::process::exit(1);
        }
        committed
    } else if let [path] = args.as_slice() {
        let path = PathBuf::from(path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, &clip)?;
        path
    } else {
        eprintln!("usage: make_test_clip <out.ogv> | --check");
        std::process::exit(2);
    };
    println!("{}: {} bytes, sha256 {digest}", path.display(), clip.len());
    Ok(())
}
