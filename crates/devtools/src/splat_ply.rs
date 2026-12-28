//! Reads the `.ply` files that Gaussian splat training writes: one `vertex` for each splat, with its place, its colour
//! as the first spherical harmonic, and its opacity, size and turn as the trained numbers.

use anyhow::{Context, Result, bail, ensure};

/// The longest header that is read.
const MAX_HEADER: usize = 64 << 10;
/// What a splat is read from, in the order of [`PlySplat`]'s fields.
const NAMES: [&str; 14] = [
    "x", "y", "z", "f_dc_0", "f_dc_1", "f_dc_2", "opacity", "scale_0", "scale_1", "scale_2",
    "rot_0", "rot_1", "rot_2", "rot_3",
];

/// A splat with the numbers of the file, which may be anything, infinities and NaN included.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlySplat {
    pub pos: [f32; 3],
    /// The first spherical harmonic of red, green and blue.
    pub harmonic: [f32; 3],
    /// The opacity before the sigmoid.
    pub opacity: f32,
    /// The natural logarithm of the standard deviation along each axis.
    pub log_size: [f32; 3],
    /// The turn as `w`, `x`, `y` and `z`, of any length.
    pub turn: [f32; 4],
}

#[derive(Clone, Copy)]
enum Kind {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

impl Kind {
    fn named(name: &str) -> Result<Kind> {
        Ok(match name {
            "char" | "int8" => Kind::I8,
            "uchar" | "uint8" => Kind::U8,
            "short" | "int16" => Kind::I16,
            "ushort" | "uint16" => Kind::U16,
            "int" | "int32" => Kind::I32,
            "uint" | "uint32" => Kind::U32,
            "float" | "float32" => Kind::F32,
            "double" | "float64" => Kind::F64,
            _ => bail!("the header has a property of the unknown type {name:?}"),
        })
    }

    fn size(self) -> usize {
        match self {
            Kind::I8 | Kind::U8 => 1,
            Kind::I16 | Kind::U16 => 2,
            Kind::I32 | Kind::U32 | Kind::F32 => 4,
            Kind::F64 => 8,
        }
    }

    /// The number at the start of `b`, or none when `b` is too short.
    fn read(self, b: &[u8]) -> Option<f32> {
        Some(match self {
            Kind::I8 => f32::from(i8::from_le_bytes(*b.first_chunk()?)),
            Kind::U8 => f32::from(*b.first()?),
            Kind::I16 => f32::from(i16::from_le_bytes(*b.first_chunk()?)),
            Kind::U16 => f32::from(u16::from_le_bytes(*b.first_chunk()?)),
            Kind::I32 => i32::from_le_bytes(*b.first_chunk()?) as f32,
            Kind::U32 => u32::from_le_bytes(*b.first_chunk()?) as f32,
            Kind::F32 => f32::from_le_bytes(*b.first_chunk()?),
            Kind::F64 => f64::from_le_bytes(*b.first_chunk()?) as f32,
        })
    }
}

struct Header {
    text: bool,
    count: usize,
    properties: Vec<(String, Kind)>,
    /// Where the splats start.
    end: usize,
}

fn read_header(bytes: &[u8]) -> Result<Header> {
    ensure!(bytes.starts_with(b"ply"), "not a .ply file");
    let (mut text, mut vertex) = (None, None);
    let mut properties = Vec::new();
    let (mut at, mut others) = (0, false);
    loop {
        let rest = &bytes[at..bytes.len().min(MAX_HEADER)];
        let length = rest.iter().position(|&b| b == b'\n');
        let length = length.context("the header has no end_header")?;
        at += length + 1;
        let line = std::str::from_utf8(&rest[..length]).context("the header is not text")?;
        let words: Vec<&str> = line.split_whitespace().collect();
        match words[..] {
            ["format", "ascii", _] => text = Some(true),
            ["format", "binary_little_endian", _] => text = Some(false),
            ["format", other, ..] => bail!(
                "the format {other} is not supported: save it as binary_little_endian or ascii"
            ),
            ["element", "chunk", _] => bail!(COMPRESSED),
            ["element", "vertex", count] => {
                ensure!(
                    vertex.is_none() && !others,
                    "vertex must be the first element"
                );
                let count = count.parse::<usize>();
                vertex = Some(count.with_context(|| format!("bad line {line:?}"))?);
            }
            // What comes after the splats is never read.
            ["element", ..] => others = true,
            ["property", ..] if others => {}
            ["property", "list", ..] => bail!("a splat cannot have a list: {line:?}"),
            ["property", _, "packed_position"] => bail!(COMPRESSED),
            ["property", kind, name] => properties.push((name.to_owned(), Kind::named(kind)?)),
            ["end_header"] => break,
            ["ply"] | ["comment", ..] | ["obj_info", ..] | [] => {}
            _ => bail!("the header has the bad line {line:?}"),
        }
    }
    let count = vertex.context("the file has no vertex element")?;
    ensure!(count > 0, "the file has no splats");
    Ok(Header {
        text: text.context("the header names no format")?,
        count,
        properties,
        end: at,
    })
}

const COMPRESSED: &str = "this is a compressed splat file: save it as a plain, uncompressed .ply";

/// Reads every splat of a `.ply` file, little endian or text. Anything else in the file is passed over.
pub fn read_ply(bytes: &[u8]) -> Result<Vec<PlySplat>> {
    let head = read_header(bytes)?;
    let body = &bytes[head.end..];
    let find = |name: &&str| head.properties.iter().position(|(n, _)| n == name);
    let missing: Vec<_> = NAMES
        .iter()
        .filter(|n| find(n).is_none())
        .copied()
        .collect();
    ensure!(
        missing.is_empty(),
        "not a Gaussian splat file: its vertices have no {}",
        missing.join(", ")
    );
    let columns: Vec<usize> = NAMES.iter().filter_map(find).collect();
    let splat = |v: [f32; 14]| PlySplat {
        pos: [v[0], v[1], v[2]],
        harmonic: [v[3], v[4], v[5]],
        opacity: v[6],
        log_size: [v[7], v[8], v[9]],
        turn: [v[10], v[11], v[12], v[13]],
    };
    // A splat takes at least this many bytes, so a count that lies is found before anything is set aside for it.
    let sizes = head.properties.iter().map(|(_, k)| k.size());
    let each = if head.text {
        2 * head.properties.len()
    } else {
        sizes.sum()
    };
    let needed = head.count.checked_mul(each);
    ensure!(
        needed.is_some_and(|n| n <= body.len() + usize::from(head.text)),
        "the file ends before its {} splats do",
        head.count
    );
    let mut out = Vec::with_capacity(head.count);
    if head.text {
        let text = std::str::from_utf8(body).context("the splats are not text")?;
        let mut words = text.split_ascii_whitespace();
        let mut row = vec![0.0f32; head.properties.len()];
        for i in 0..head.count {
            for value in &mut row {
                let word = words
                    .next()
                    .with_context(|| format!("splat {i} is cut off"))?;
                let number = word.parse();
                *value = number.with_context(|| format!("splat {i}: {word:?} is not a number"))?;
            }
            out.push(splat(std::array::from_fn(|k| row[columns[k]])));
        }
        return Ok(out);
    }
    let mut starts = vec![0; head.properties.len()];
    for i in 1..starts.len() {
        starts[i] = starts[i - 1] + head.properties[i - 1].1.size();
    }
    for row in body.chunks_exact(each).take(head.count) {
        let value = |k: usize| {
            head.properties[columns[k]]
                .1
                .read(&row[starts[columns[k]]..])
        };
        out.push(splat(std::array::from_fn(|k| value(k).unwrap_or(f32::NAN))));
    }
    Ok(out)
}
