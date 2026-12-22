//! VP-32: a clip's bytes arrive over the network into a bounded window that the decoder reads from.

use std::sync::{Arc, Mutex};

use video::{ClipBytes, FileBytes, VideoDecoder, VideoError};
use web::video::{FetchQueue, FetchRequest, Transport, WEB_FETCH_CHUNK, WEB_FETCH_WINDOW, WebPump};

const CLIP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/intro.ogv");

/// Serves `file` from memory, at most `step` bytes per poll, and records what was asked for.
struct Memory {
    file: Vec<u8>,
    step: usize,
    open: Option<(FetchRequest, u64)>,
    asked: Arc<Mutex<Vec<(u64, u64)>>>,
}

impl Transport for Memory {
    fn poll(&mut self, queue: &mut FetchQueue) {
        for request in queue.requests() {
            self.asked
                .lock()
                .unwrap()
                .push((request.offset, request.len));
            let offset = request.offset;
            self.open = Some((request, offset));
        }
        let Some((request, at)) = self.open.as_mut() else {
            return;
        };
        let end = (request.offset + request.len).min(self.file.len() as u64);
        let take = (end - *at).min(self.step as u64);
        queue.deliver(
            request.serial,
            *at,
            &self.file[*at as usize..(*at + take) as usize],
        );
        *at += take;
        if *at >= end {
            queue.done(request.serial, Some(self.file.len() as u64));
            self.open = None;
        }
    }
}

type Asked = Arc<Mutex<Vec<(u64, u64)>>>;

fn pump(file: Vec<u8>, step: usize) -> (WebPump, Asked) {
    let asked = Asked::default();
    let transport = Memory {
        file,
        step,
        open: None,
        asked: asked.clone(),
    };
    (WebPump::with_transport(Box::new(transport)), asked)
}

fn counting(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

/// Reads at `offset`, polling until the bytes are there.
fn read(pump: &WebPump, bytes: &mut dyn ClipBytes, offset: u64, len: usize) -> Vec<u8> {
    let mut out = vec![0; len];
    for _ in 0..10_000 {
        match bytes.read_at(offset, &mut out) {
            Ok(n) => {
                out.truncate(n);
                return out;
            }
            Err(VideoError::Pending(_)) => pump.poll(),
            Err(other) => panic!("{other:?}"),
        }
    }
    panic!("never arrived");
}

#[test]
fn bytes_arrive_in_chunks_and_the_length_is_known_first() {
    let file = counting(3 * WEB_FETCH_WINDOW);
    let (pump, asked) = pump(file.clone(), WEB_FETCH_CHUNK);
    let mut bytes = pump.open("videos/a.ogv", file.len() as u64);
    assert_eq!(bytes.len(), file.len() as u64);
    let mut out = [0; 16];
    assert!(matches!(
        bytes.read_at(0, &mut out),
        Err(VideoError::Pending(_))
    ));
    assert_eq!(read(&pump, &mut bytes, 0, 16), file[..16]);
    for _ in 0..20 {
        pump.poll();
    }
    // The window is full ahead of the read point and asks for no more.
    let fetched: u64 = asked.lock().unwrap().iter().map(|a| a.1).sum();
    assert_eq!(fetched, WEB_FETCH_WINDOW as u64);
    assert!(
        asked
            .lock()
            .unwrap()
            .iter()
            .all(|a| a.1 <= WEB_FETCH_CHUNK as u64)
    );
    assert!(bytes.window_len() <= WEB_FETCH_WINDOW);
    for offset in (0..file.len()).step_by(100_000) {
        let want = read(&pump, &mut bytes, offset as u64, 100);
        assert_eq!(want, file[offset..(offset + 100).min(file.len())]);
        assert!(bytes.window_len() <= WEB_FETCH_WINDOW);
    }
    assert_eq!(
        read(&pump, &mut bytes, file.len() as u64, 8),
        Vec::<u8>::new()
    );
    // Going back past the window fetches that range again.
    asked.lock().unwrap().clear();
    assert_eq!(read(&pump, &mut bytes, 10, 4), file[10..14]);
    assert_eq!(asked.lock().unwrap()[0].0, 10);
}

#[test]
fn a_second_reader_has_its_own_window_and_a_reopened_one_keeps_it() {
    let file = counting(2 * WEB_FETCH_WINDOW);
    let (pump, asked) = pump(file.clone(), WEB_FETCH_CHUNK);
    let len = file.len() as u64;
    let mut first = pump.open("videos/a.ogv", len);
    read(&pump, &mut first, 0, 8);
    let mut second = pump.open("videos/a.ogv", len);
    let far = len - 8;
    assert_eq!(read(&pump, &mut second, far, 8), file[far as usize..]);
    assert_eq!(read(&pump, &mut first, 0, 8), file[..8]);
    drop(first);
    asked.lock().unwrap().clear();
    let mut again = pump.open("videos/a.ogv", len);
    let mut out = [0; 8];
    assert_eq!(again.read_at(0, &mut out).unwrap(), 8);
}

#[test]
fn a_file_of_another_length_is_corrupt() {
    for (served, expected) in [(100, 200), (200, 100)] {
        let (pump, _) = pump(counting(served), 64);
        let mut bytes = pump.open("videos/a.ogv", expected);
        let mut out = [0; 8];
        let mut last = bytes.read_at(0, &mut out);
        for _ in 0..10 {
            pump.poll();
            last = bytes.read_at(0, &mut out);
        }
        assert!(matches!(last, Err(VideoError::Corrupt(_))), "{last:?}");
    }
}

#[test]
fn a_clip_decodes_the_same_through_a_trickling_fetch() {
    let file = std::fs::read(CLIP).unwrap();
    let len = file.len() as u64;
    let (pump, _) = pump(file, 700);
    let mut decoder = None;
    for _ in 0..1000 {
        match VideoDecoder::open(Box::new(pump.open("videos/intro.ogv", len))) {
            Ok(open) => {
                decoder = Some(open);
                break;
            }
            Err(VideoError::Pending(_)) => pump.poll(),
            Err(other) => panic!("{other:?}"),
        }
    }
    let mut decoder = decoder.expect("the headers arrived");
    let mut local = VideoDecoder::open(Box::new(FileBytes::open(CLIP.as_ref()).unwrap())).unwrap();
    for target in [30, 3] {
        let mut expected = Vec::new();
        local.frame(target, &mut expected).unwrap();
        let mut got = None;
        for _ in 0..1000 {
            let mut frame = Vec::new();
            match decoder.frame(target, &mut frame) {
                Ok(()) => {
                    got = Some(frame);
                    break;
                }
                Err(VideoError::Pending(_)) => pump.poll(),
                Err(other) => panic!("{other:?}"),
            }
        }
        assert_eq!(got.expect("the frame arrived"), expected);
    }
}
