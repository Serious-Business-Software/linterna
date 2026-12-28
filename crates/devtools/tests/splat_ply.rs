//! Reading the `.ply` files of Gaussian splat training, from small files made here.

use devtools::splat_ply::{PlySplat, read_ply};
use proptest::prelude::*;

/// The properties in the order that training writes them, with some that the reader passes over.
const NAMES: [&str; 20] = [
    "x", "y", "z", "nx", "ny", "nz", "f_dc_0", "f_dc_1", "f_dc_2", "f_rest_0", "f_rest_1",
    "f_rest_2", "opacity", "scale_0", "scale_1", "scale_2", "rot_0", "rot_1", "rot_2", "rot_3",
];

fn header(format: &str, count: &str) -> String {
    let names = NAMES.map(|n| format!("property float {n}\n")).concat();
    format!(
        "ply\nformat {format} 1.0\ncomment made by a test\nelement vertex {count}\n{names}end_header\n"
    )
}

/// Splat `i`: property `k` is `100 * i + k`.
fn row(i: usize) -> [f32; 20] {
    std::array::from_fn(|k| (100 * i + k) as f32)
}

fn binary(count: usize) -> Vec<u8> {
    let mut out = header("binary_little_endian", &count.to_string()).into_bytes();
    out.extend((0..count).flat_map(row).flat_map(f32::to_le_bytes));
    out
}

fn text(count: usize) -> String {
    let line = |i| row(i).map(|v| v.to_string()).join(" ") + "\n";
    header("ascii", &count.to_string()) + &(0..count).map(line).collect::<String>()
}

fn splat(i: usize) -> PlySplat {
    let v = row(i);
    PlySplat {
        pos: [v[0], v[1], v[2]],
        harmonic: [v[6], v[7], v[8]],
        opacity: v[12],
        log_size: [v[13], v[14], v[15]],
        turn: [v[16], v[17], v[18], v[19]],
    }
}

fn problem(bytes: &[u8]) -> String {
    format!("{:#}", read_ply(bytes).unwrap_err())
}

#[test]
fn binary_and_text_files_give_the_same_splats() {
    let expected: Vec<_> = (0..3).map(splat).collect();
    assert_eq!(read_ply(&binary(3)).unwrap(), expected);
    assert_eq!(read_ply(text(3).as_bytes()).unwrap(), expected);
}

#[test]
fn windows_line_ends_other_types_and_later_elements_are_read() {
    assert_eq!(
        read_ply(text(2).replace('\n', "\r\n").as_bytes())
            .unwrap()
            .len(),
        2
    );
    // A byte before the place and a double for `x` move everything after them.
    let head = header("binary_little_endian", "1")
        .replace(
            "property float x\n",
            "property uchar kept\nproperty double x\n",
        )
        .replace(
            "end_header",
            "element face 1\nproperty list uchar int vertex_index\nend_header",
        );
    let mut bytes = head.into_bytes();
    bytes.push(1);
    bytes.extend(7.5f64.to_le_bytes());
    bytes.extend(row(0)[1..].iter().flat_map(|v| v.to_le_bytes()));
    bytes.extend([3, 0, 0, 0, 0]);
    let expected = PlySplat {
        pos: [7.5, 1.0, 2.0],
        ..splat(0)
    };
    assert_eq!(read_ply(&bytes).unwrap(), [expected]);
}

#[test]
fn a_file_that_cannot_be_read_says_why() {
    let head = |from: &str, to: &str| text(1).replace(from, to).into_bytes();
    assert_eq!(problem(b"glTF"), "not a .ply file");
    assert_eq!(
        problem(b"ply\nformat ascii 1.0\n"),
        "the header has no end_header"
    );
    let big = head("format ascii", "format binary_big_endian");
    assert!(problem(&big).starts_with("the format binary_big_endian is not supported"));
    let mesh = head("property float rot_3\n", "");
    assert!(problem(&mesh).ends_with("no rot_3"), "{}", problem(&mesh));
    let packed = head("float x\n", "uint packed_position\n");
    assert!(problem(&packed).contains("compressed"));
    let packed = head("element vertex 1", "element chunk 1\nelement vertex 1");
    assert!(problem(&packed).contains("compressed"));
    assert!(problem(&head("float nx", "list uchar int nx")).contains("list"));
    assert!(problem(&head("float nx", "half nx")).contains("half"));
    assert!(problem(&head("element vertex 1", "element vertex -1")).contains("-1"));
    assert!(problem(&head("element vertex 1", "element vertex 0")).contains("no splats"));
    assert!(problem(&head("element vertex 1\n", "")).contains("no vertex"));
    assert!(problem(&head("\n0 1 2", "\n0 one 2")).contains("\"one\""));
}

#[test]
fn a_count_that_the_file_does_not_hold_is_refused() {
    let full = binary(2);
    assert!(problem(&full[..full.len() - 1]).contains("ends before its 2 splats"));
    // Times 80 bytes these overflow, or would set aside more memory than there is.
    for count in [
        "1000000000000",
        "230584300921369396",
        "18446744073709551615",
    ] {
        for format in ["binary_little_endian", "ascii"] {
            assert!(problem(header(format, count).as_bytes()).contains("ends before"));
        }
    }
    let huge = header("ascii", "99999999999999999999999");
    assert!(problem(huge.as_bytes()).contains("99999999999999999999999"));
    let short = text(2).replace("\n100 101 ", "\n");
    assert!(problem(short.as_bytes()).contains("splat 1 is cut off"));
}

#[test]
fn a_header_without_end_is_not_searched_for_ever() {
    let endless = format!("ply\n{}", "comment\n".repeat(20_000));
    assert_eq!(problem(endless.as_bytes()), "the header has no end_header");
}

proptest! {
    #[test]
    fn no_file_breaks_the_reader(
        words in any::<bool>(),
        edits in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 0..8),
        cut in any::<prop::sample::Index>(),
    ) {
        let mut bytes = if words { text(2).into_bytes() } else { binary(2) };
        for (at, value) in edits {
            let at = at.index(bytes.len());
            bytes[at] = value;
        }
        let _ = read_ply(&bytes);
        bytes.truncate(cut.index(bytes.len()));
        let _ = read_ply(&bytes);
    }
}
