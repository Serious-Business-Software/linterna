//! Reading WAV files, and handing samples to another thread.

use handheld::sound::{Wave, channel};

/// A WAV file with one chunk before its samples that nobody asked for, as many tools write.
fn wav(format: u16, channels: u16, rate: u32, bits: u16, data: &[u8]) -> &'static [u8] {
    let mut file = b"RIFF\0\0\0\0WAVELIST\x03\0\0\0abc\0fmt \x10\0\0\0".to_vec();
    let block = channels * bits / 8;
    file.extend(format.to_le_bytes());
    file.extend(channels.to_le_bytes());
    file.extend(rate.to_le_bytes());
    file.extend((rate * u32::from(block)).to_le_bytes());
    file.extend(block.to_le_bytes());
    file.extend(bits.to_le_bytes());
    file.extend(b"data");
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    file.leak()
}

fn blip() -> &'static [u8] {
    wav(1, 1, 11_025, 8, &[128, 255, 0])
}

#[test]
fn samples_are_read_in_every_width() {
    let mono = Wave::new(blip()).unwrap();
    assert_eq!(
        (mono.rate(), mono.frames(), mono.stereo(), mono.bytes()),
        (11_025, 3, false, 3)
    );
    assert_eq!(
        [0, 1, 2, 3].map(|i| mono.at(i)),
        [[0; 2], [32_512; 2], [-32_768; 2], [0; 2]]
    );
    let stereo = Wave::new(wav(1, 2, 22_050, 8, &[0, 128, 128, 255, 9])).unwrap();
    assert_eq!(
        (stereo.frames(), stereo.stereo()),
        (2, true),
        "half a pair is left out"
    );
    assert_eq!([stereo.at(0), stereo.at(1)], [[-32_768, 0], [0, 32_512]]);
    let wide = Wave::new(wav(0xFFFE, 1, 44_100, 16, &[1, 0, 0xff, 0xff])).unwrap();
    assert_eq!([wide.at(0), wide.at(1)], [[1; 2], [-1; 2]]);
    let both = Wave::new(wav(1, 2, 44_100, 16, &[0, 0x80, 0xff, 0x7f])).unwrap();
    assert_eq!(both.at(0), [i16::MIN, i16::MAX]);
}

#[test]
fn a_file_that_cannot_be_played_says_why() {
    let error = |file| Wave::new(file).unwrap_err();
    assert!(error(b"hello").contains("not a WAV"));
    assert!(error(&blip()[..blip().len() - 1]).contains("cut short"));
    assert!(error(&blip()[..40]).contains("cut short"));
    assert!(error(&blip()[..12]).contains("without samples"));
    assert!(error(wav(1, 1, 44_100, 16, &[])).contains("without samples"));
    assert!(error(wav(3, 1, 44_100, 32, &[0; 4])).contains("PCM"));
    assert!(error(wav(1, 1, 44_100, 24, &[0; 6])).contains("16-bit"));
    assert!(error(wav(1, 6, 44_100, 16, &[0; 12])).contains("stereo"));
    assert!(error(wav(1, 1, 0, 16, &[0; 2])).contains("sample rate"));
}

#[test]
fn the_channel_keeps_the_order_and_counts_what_is_missing() {
    let (mut feed, mut tap) = channel(3);
    let (mut l, mut r) = ([9; 2], [9; 2]);
    assert_eq!(tap.fill(&mut l, &mut r), 0);
    assert_eq!((l, r, feed.missed()), ([0; 2], [0; 2], 2));
    feed.push(&[[1, -1], [2, -2], [i16::MIN, i16::MAX], [4, 4]]);
    assert_eq!(feed.space(), 0, "the fourth did not fit");
    assert_eq!(tap.fill(&mut l, &mut r), 2);
    assert_eq!((l, r, feed.space()), ([1, 2], [-1, -2], 2));
    assert_eq!(tap.fill(&mut l, &mut r), 1);
    assert_eq!((l, r, feed.missed()), ([i16::MIN, 0], [i16::MAX, 0], 3));
}

#[test]
fn the_channel_works_between_threads() {
    const COUNT: usize = 100_000;
    let (mut feed, mut tap) = channel(500);
    let reader = std::thread::spawn(move || {
        let (mut l, mut r) = ([0; 64], [0; 64]);
        let mut heard = Vec::with_capacity(COUNT + 64);
        // Ends however the threads take turns: a try that finds nothing gives the other one its turn.
        for _ in 0..50_000_000 {
            let taken = tap.fill(&mut l, &mut r);
            heard.extend(l[..taken].iter().zip(&r[..taken]).map(|(l, r)| [*l, *r]));
            if heard.len() >= COUNT {
                break;
            }
            if taken == 0 {
                std::thread::yield_now();
            }
        }
        heard
    });
    let sample = |i: usize| [i as i16, (i >> 8) as i16];
    let mut sent = 0;
    while sent < COUNT && !reader.is_finished() {
        let more = feed.space().min(COUNT - sent);
        let samples: Vec<_> = (sent..sent + more).map(sample).collect();
        feed.push(&samples);
        sent += more;
        std::thread::yield_now();
    }
    let heard = reader.join().unwrap();
    assert!(heard.into_iter().eq((0..COUNT).map(sample)));
}
