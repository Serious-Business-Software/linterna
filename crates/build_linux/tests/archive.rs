//! Deterministic pure-Rust USTAR + RFC 1952 gzip writer tests.

use build_linux::archive::{TarEntry, crc32, write_tar_gz};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

fn temp_file(label: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "build-linux-archive-{label}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("out.tar.gz")
}

struct ParsedTarEntry {
    path: String,
    mode: u32,
    uid: u32,
    gid: u32,
    mtime: u64,
    bytes: Vec<u8>,
}

fn parse_octal(field: &[u8]) -> u64 {
    let end = field
        .iter()
        .position(|&b| b == 0 || b == b' ')
        .unwrap_or(field.len());
    let text = std::str::from_utf8(&field[..end]).unwrap().trim();
    u64::from_str_radix(text, 8).unwrap()
}

fn parse_cstr(field: &[u8]) -> String {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    std::str::from_utf8(&field[..end]).unwrap().to_string()
}

fn gunzip_and_parse_ustar(gz: &[u8]) -> Vec<ParsedTarEntry> {
    assert!(gz.len() >= 18, "gzip stream too short");
    assert_eq!(&gz[..4], &[0x1f, 0x8b, 0x08, 0x00], "RFC 1952 header");
    assert_eq!(&gz[4..8], &[0, 0, 0, 0], "deterministic mtime = 0");
    assert_eq!(gz[9], 0x03, "Unix OS byte");

    let payload = &gz[10..gz.len() - 8];
    let trailer = &gz[gz.len() - 8..];
    let expected_crc = u32::from_le_bytes(trailer[..4].try_into().unwrap());
    let expected_isize = u32::from_le_bytes(trailer[4..8].try_into().unwrap());

    let tar = miniz_oxide::inflate::decompress_to_vec(payload).expect("valid raw deflate stream");
    assert_eq!(crc32(&tar), expected_crc, "gzip CRC32 mismatch");
    assert_eq!(tar.len() as u32, expected_isize, "gzip ISIZE mismatch");
    assert_eq!(tar.len() % 512, 0, "tar must be 512-byte aligned");

    let mut entries = Vec::new();
    let mut offset = 0;
    while offset + 512 <= tar.len() {
        let header = &tar[offset..offset + 512];
        if header.iter().all(|&b| b == 0) {
            assert!(
                offset + 1024 <= tar.len()
                    && tar[offset + 512..offset + 1024].iter().all(|&b| b == 0),
                "expected two 512-byte zero terminator blocks"
            );
            assert_eq!(
                offset + 1024,
                tar.len(),
                "no trailing garbage after EOF blocks"
            );
            break;
        }
        assert_eq!(&header[257..263], b"ustar\0", "ustar magic");
        assert_eq!(&header[263..265], b"00", "ustar version");
        assert_eq!(header[156], b'0', "regular file typeflag");

        let stored_sum = parse_octal(&header[148..156]);
        let computed_sum: u64 = header
            .iter()
            .enumerate()
            .map(|(i, &b)| {
                if (148..156).contains(&i) {
                    u64::from(b' ')
                } else {
                    u64::from(b)
                }
            })
            .sum();
        assert_eq!(stored_sum, computed_sum, "USTAR header checksum mismatch");

        let name = parse_cstr(&header[0..100]);
        let prefix = parse_cstr(&header[345..500]);
        let path = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let mode = parse_octal(&header[100..108]) as u32;
        let uid = parse_octal(&header[108..116]) as u32;
        let gid = parse_octal(&header[116..124]) as u32;
        let size = parse_octal(&header[124..136]) as usize;
        let mtime = parse_octal(&header[136..148]);

        offset += 512;
        let bytes = tar[offset..offset + size].to_vec();
        let padded = (size + 511) & !511;
        assert!(
            tar[offset + size..offset + padded].iter().all(|&b| b == 0),
            "data padding bytes must be zero"
        );
        offset += padded;

        entries.push(ParsedTarEntry {
            path,
            mode,
            uid,
            gid,
            mtime,
            bytes,
        });
    }
    entries
}

#[test]
fn tar_gz_round_trips_executable_and_data_entries_deterministically() {
    let dest_a = temp_file("roundtrip-a");
    let dest_b = temp_file("roundtrip-b");
    let entries = vec![
        TarEntry {
            path: "CoinRush-1.0.0-1-linux-x86_64\\videos\\intro.ogv".to_string(),
            bytes: b"OggS-video-payload".to_vec(),
            mode: 0o644,
        },
        TarEntry {
            path: "CoinRush-1.0.0-1-linux-x86_64/empty.bin".to_string(),
            bytes: Vec::new(),
            mode: 0o644,
        },
        TarEntry {
            path: "CoinRush-1.0.0-1-linux-x86_64/coin_rush".to_string(),
            bytes: vec![0x7f, b'E', b'L', b'F', 2, 1, 1, 0],
            mode: 0o755,
        },
    ];

    write_tar_gz(&dest_a, &entries).unwrap();
    write_tar_gz(&dest_b, &entries).unwrap();

    let bytes_a = std::fs::read(&dest_a).unwrap();
    let bytes_b = std::fs::read(&dest_b).unwrap();
    assert_eq!(bytes_a, bytes_b, "archives must be byte-identical");

    let parsed = gunzip_and_parse_ustar(&bytes_a);
    assert_eq!(parsed.len(), 3);
    assert_eq!(parsed[0].path, "CoinRush-1.0.0-1-linux-x86_64/coin_rush");
    assert_eq!(parsed[0].mode, 0o755);
    assert_eq!(parsed[0].bytes, vec![0x7f, b'E', b'L', b'F', 2, 1, 1, 0]);
    assert_eq!(parsed[1].path, "CoinRush-1.0.0-1-linux-x86_64/empty.bin");
    assert_eq!(parsed[1].mode, 0o644);
    assert!(parsed[1].bytes.is_empty());
    assert_eq!(
        parsed[2].path,
        "CoinRush-1.0.0-1-linux-x86_64/videos/intro.ogv"
    );
    assert_eq!(parsed[2].mode, 0o644);
    assert_eq!(parsed[2].bytes, b"OggS-video-payload");
    for entry in &parsed {
        assert_eq!(entry.uid, 0);
        assert_eq!(entry.gid, 0);
        assert_eq!(entry.mtime, 0);
    }

    let _ = std::fs::remove_dir_all(dest_a.parent().unwrap());
    let _ = std::fs::remove_dir_all(dest_b.parent().unwrap());
}

#[test]
fn tar_gz_splits_long_paths_across_ustar_prefix_and_name() {
    let dest = temp_file("long-path");
    let long_path = format!(
        "SuperLongGameTitle-1.0.0-42-linux-x86_64/videos/{}/{}/cutscene_final.ogv",
        "chapter_one_opening_sequence_assets", "nested_director_cut_high_bitrate"
    );
    assert!(long_path.len() > 100 && long_path.len() <= 255);

    write_tar_gz(
        &dest,
        &[TarEntry {
            path: long_path.clone(),
            bytes: b"cutscene".to_vec(),
            mode: 0o644,
        }],
    )
    .unwrap();

    let parsed = gunzip_and_parse_ustar(&std::fs::read(&dest).unwrap());
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].path, long_path);
    assert_eq!(parsed[0].bytes, b"cutscene");

    let _ = std::fs::remove_dir_all(dest.parent().unwrap());
}

#[test]
fn tar_gz_rejects_invalid_or_unsplittable_paths() {
    let dest = temp_file("invalid");
    let too_long_filename = format!("root/{}.ogv", "a".repeat(101));
    let over_255 = format!(
        "{}/{}/{}/clip.ogv",
        "a".repeat(90),
        "b".repeat(90),
        "c".repeat(90)
    );
    for bad in [
        "",
        "/abs/path",
        "root/trailing/",
        "root//double",
        "root/./dot",
        "root/../escape",
        "root/nul\0byte",
        &too_long_filename,
        &over_255,
    ] {
        let err = write_tar_gz(
            &dest,
            &[TarEntry {
                path: bad.to_string(),
                bytes: b"x".to_vec(),
                mode: 0o644,
            }],
        );
        assert!(err.is_err(), "expected error for bad path {bad:?}");
    }

    let dup = write_tar_gz(
        &dest,
        &[
            TarEntry {
                path: "root/same.txt".to_string(),
                bytes: b"1".to_vec(),
                mode: 0o644,
            },
            TarEntry {
                path: "root\\same.txt".to_string(),
                bytes: b"2".to_vec(),
                mode: 0o644,
            },
        ],
    );
    assert!(dup.is_err(), "duplicate normalized path must be rejected");

    let _ = std::fs::remove_dir_all(dest.parent().unwrap());
}
