//! VP-33: how the browser's fetch maps a clip to a request and a response back to the clip's bytes.

use game::video::{ClipMeta, VideoBus, VideoId};
use runtime::video::{BytesOpener, VideoStore};
use video::{ClipBytes, VideoDecoder, VideoError};
use web::video::{FetchQueue, Transport, WebOpener, WebPump, response_range};

const META: ClipMeta = ClipMeta {
    id: VideoId(0),
    name: "intro",
    file: "intro.ogv",
    width: 320,
    height: 180,
    fps_num: 24,
    fps_den: 1,
    frames: 48,
    audio_rate: 48_000,
    audio_channels: 2,
    audio_frames: 96_000,
    bus: VideoBus::Music,
    volume: 255,
    captions: &[],
    license: "CC0-1.0",
    attribution: "Linterna",
    sha256: "7e4ccc98840e19bf290c37d70a0969c2fc086b52c30e2ac4ae0b5113d4a6d277",
    bytes: 25_476,
};

const CLIP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/intro.ogv");

/// A server without ranges: every request is answered with the whole file from 0.
struct NoRanges(Vec<u8>);

impl Transport for NoRanges {
    fn poll(&mut self, queue: &mut FetchQueue) {
        for request in queue.requests() {
            assert_eq!(request.url, "videos/intro.ogv");
            let (start, total) = response_range(200, request.offset, None).unwrap();
            queue.deliver(request.serial, start, &self.0);
            queue.done(request.serial, total.or(Some(self.0.len() as u64)));
        }
    }
}

#[test]
fn a_response_says_where_its_bytes_go() {
    assert_eq!(
        response_range(206, 100, Some("bytes 100-199/25476")),
        Ok((100, Some(25_476)))
    );
    assert_eq!(
        response_range(206, 100, Some("bytes 100-199/*")),
        Ok((100, None))
    );
    // A cross-origin server may not expose the header.
    assert_eq!(response_range(206, 100, None), Ok((100, None)));
    assert_eq!(response_range(200, 100, None), Ok((0, None)));
    assert!(response_range(404, 0, None).unwrap_err().contains("404"));
    assert!(response_range(416, 9, None).unwrap_err().contains("416"));
}

#[test]
fn the_web_opener_reads_the_clip_beside_the_page() {
    let file = std::fs::read(CLIP).unwrap();
    let pump = WebPump::with_transport(Box::new(NoRanges(file.clone())));
    let opener = WebOpener::new(pump.clone());
    let mut bytes = opener.open(&META, None, 25_476).unwrap();
    assert_eq!(bytes.len(), 25_476);
    let mut out = [0; 4];
    assert!(matches!(
        bytes.read_at(0, &mut out),
        Err(VideoError::Pending(_))
    ));
    pump.poll();
    assert_eq!(bytes.read_at(0, &mut out).unwrap(), 4);
    assert_eq!(&out, b"OggS");
    drop(bytes);

    let mut store = VideoStore::with_opener(Box::new(opener));
    let bytes = store.bytes(&META).unwrap();
    let mut decoder = VideoDecoder::open(bytes).unwrap();
    let mut frame = Vec::new();
    decoder.frame(30, &mut frame).unwrap();
    assert_eq!(frame.len(), 320 * 180 * 4);
}

#[test]
fn the_browser_pump_is_quiet_off_the_web() {
    let pump = WebPump::new();
    let mut bytes = pump.open("videos/intro.ogv", 10);
    pump.poll();
    let mut out = [0; 4];
    assert!(matches!(
        bytes.read_at(0, &mut out),
        Err(VideoError::Pending(_))
    ));
}
