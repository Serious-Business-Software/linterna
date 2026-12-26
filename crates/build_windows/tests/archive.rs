//! Deterministic pure-Rust PKZIP writer tests: headers, CRC32, deflate round-trip, empty files,
//! path normalization, and invalid path rejection.

use build_windows::archive::{ZipEntry, crc32, write_zip};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

fn temp_zip(label: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "build-win-zip-{}-{}-{n}",
        std::process::id(),
        label
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("out.zip")
}

fn read_u16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn read_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedEntry {
    name: String,
    method: u16,
    crc: u32,
    uncompressed_size: u32,
    data: Vec<u8>,
}

fn parse_zip(bytes: &[u8]) -> Vec<ParsedEntry> {
    assert!(bytes.len() >= 22, "zip shorter than EOCD");
    let eocd = bytes.len() - 22;
    assert_eq!(read_u32(bytes, eocd), 0x0605_4b50, "missing EOCD signature");
    let count = read_u16(bytes, eocd + 10) as usize;
    assert_eq!(read_u16(bytes, eocd + 8) as usize, count);
    let cd_size = read_u32(bytes, eocd + 12) as usize;
    let cd_offset = read_u32(bytes, eocd + 16) as usize;
    assert_eq!(cd_offset + cd_size, eocd, "CD must end directly at EOCD");

    let mut entries = Vec::with_capacity(count);
    let mut cd_pos = cd_offset;
    for _ in 0..count {
        assert_eq!(
            read_u32(bytes, cd_pos),
            0x0201_4b50,
            "missing central directory signature"
        );
        let method = read_u16(bytes, cd_pos + 10);
        let crc = read_u32(bytes, cd_pos + 16);
        let comp_size = read_u32(bytes, cd_pos + 20) as usize;
        let uncomp_size = read_u32(bytes, cd_pos + 24);
        let name_len = read_u16(bytes, cd_pos + 28) as usize;
        let extra_len = read_u16(bytes, cd_pos + 30) as usize;
        let comment_len = read_u16(bytes, cd_pos + 32) as usize;
        let local_offset = read_u32(bytes, cd_pos + 42) as usize;
        let cd_name = std::str::from_utf8(&bytes[cd_pos + 46..cd_pos + 46 + name_len])
            .unwrap()
            .to_string();
        cd_pos += 46 + name_len + extra_len + comment_len;

        assert_eq!(
            read_u32(bytes, local_offset),
            0x0403_4b50,
            "missing local header signature"
        );
        assert_eq!(read_u16(bytes, local_offset + 8), method);
        assert_eq!(read_u32(bytes, local_offset + 14), crc);
        assert_eq!(read_u32(bytes, local_offset + 18) as usize, comp_size);
        assert_eq!(read_u32(bytes, local_offset + 22), uncomp_size);
        let local_name_len = read_u16(bytes, local_offset + 26) as usize;
        let local_extra_len = read_u16(bytes, local_offset + 28) as usize;
        let local_name =
            std::str::from_utf8(&bytes[local_offset + 30..local_offset + 30 + local_name_len])
                .unwrap();
        assert_eq!(local_name, cd_name);

        let payload_start = local_offset + 30 + local_name_len + local_extra_len;
        let payload = &bytes[payload_start..payload_start + comp_size];
        let data = match method {
            0 => payload.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec(payload).unwrap(),
            other => panic!("unexpected compression method {other}"),
        };
        assert_eq!(data.len() as u32, uncomp_size);
        assert_eq!(crc32(&data), crc);

        entries.push(ParsedEntry {
            name: cd_name,
            method,
            crc,
            uncompressed_size: uncomp_size,
            data,
        });
    }
    assert_eq!(cd_pos, eocd, "central directory length mismatch");
    entries
}

#[test]
fn crc32_matches_ieee_test_vectors() {
    assert_eq!(crc32(b""), 0);
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
}

#[test]
fn zip_round_trips_deflated_and_empty_entries_deterministically() {
    let zip_a = temp_zip("det-a");
    let zip_b = temp_zip("det-b");
    let big_payload = b"linterna-windows-binary-payload-".repeat(64);
    let clip_payload = b"OggS-fake-video-stream-bytes".repeat(16);

    // Deliberately unsorted, with backslash separator on Windows-style path and a 0-byte empty file.
    let entries = vec![
        ZipEntry {
            path: r"CoinRush-1.0.0-1-windows-x86_64\videos\intro.ogv".into(),
            bytes: clip_payload.clone(),
        },
        ZipEntry {
            path: "CoinRush-1.0.0-1-windows-x86_64/empty.bin".into(),
            bytes: Vec::new(),
        },
        ZipEntry {
            path: "CoinRush-1.0.0-1-windows-x86_64/coin_rush.exe".into(),
            bytes: big_payload.clone(),
        },
    ];

    write_zip(&zip_a, &entries).unwrap();
    write_zip(&zip_b, &entries).unwrap();

    let raw_a = std::fs::read(&zip_a).unwrap();
    let raw_b = std::fs::read(&zip_b).unwrap();
    assert_eq!(
        raw_a, raw_b,
        "zip output must be byte-for-byte deterministic"
    );

    let parsed = parse_zip(&raw_a);
    assert_eq!(parsed.len(), 3);
    assert_eq!(
        parsed.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        vec![
            "CoinRush-1.0.0-1-windows-x86_64/coin_rush.exe",
            "CoinRush-1.0.0-1-windows-x86_64/empty.bin",
            "CoinRush-1.0.0-1-windows-x86_64/videos/intro.ogv",
        ]
    );
    assert_eq!(
        parsed[0].method, 8,
        "compressible payload should use deflate"
    );
    assert_eq!(parsed[0].data, big_payload);
    assert_eq!(parsed[1].method, 0, "empty file should be stored");
    assert_eq!(parsed[1].crc, 0);
    assert_eq!(parsed[1].uncompressed_size, 0);
    assert!(parsed[1].data.is_empty());
    assert_eq!(parsed[2].data, clip_payload);

    let _ = std::fs::remove_dir_all(zip_a.parent().unwrap());
    let _ = std::fs::remove_dir_all(zip_b.parent().unwrap());
}

#[test]
fn zip_rejects_invalid_and_duplicate_entry_paths() {
    let dest = temp_zip("invalid");
    for bad in [
        "",
        "/leading/slash.txt",
        r"\leading\backslash.txt",
        "trailing/slash/",
        "dir/../escape.txt",
        "dir/./dot.txt",
        "dir//double.txt",
        "C:/drive/path.txt",
        "nul\0byte.txt",
    ] {
        let entry = ZipEntry {
            path: bad.into(),
            bytes: b"x".to_vec(),
        };
        assert!(
            write_zip(&dest, &[entry]).is_err(),
            "expected invalid path {bad:?} to be rejected"
        );
    }

    let dup = vec![
        ZipEntry {
            path: "root/videos/intro.ogv".into(),
            bytes: b"a".to_vec(),
        },
        ZipEntry {
            path: r"root\videos\intro.ogv".into(),
            bytes: b"b".to_vec(),
        },
    ];
    assert!(
        write_zip(&dest, &dup).is_err(),
        "duplicate normalized paths must be rejected"
    );

    let _ = std::fs::remove_dir_all(dest.parent().unwrap());
}
