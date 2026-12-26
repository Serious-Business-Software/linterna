use crate::animation::{RawClipAsset3d, SkinBindAsset3d};
use crate::extract::ModelSimData;
use crate::l3d::{Enc, enc_clip, enc_sim, enc_skin};
use crate::l3d_dec::{Dec, dec_clip, dec_sim, dec_skin};
use crate::l3d2_types::*;
use crate::model::ModelAsset3d;
use crate::wire::Asset3dError;
use fixed::{Fx, QuatFx};
use sha2::{Digest, Sha256};

const Q30_INV_SQRT2: i128 = 759_250_125;
const Q30_MAX_I16: i128 = 32_767;
const ONE_Q60: i128 = 1i128 << 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct L3dSimBundle {
    pub sim_fingerprint: [u8; 32],
    pub sim: ModelSimData,
    pub skins: Vec<SkinBindAsset3d>,
    pub clips: Vec<RawClipAsset3d>,
    pub morph_count: u16,
    pub default_morph_weights: Vec<Fx>,
}

fn err(msg: &'static str) -> Asset3dError {
    Asset3dError::InvalidL3d(msg)
}

fn ensure(cond: bool, msg: &'static str) -> Result<(), Asset3dError> {
    cond.then_some(()).ok_or_else(|| err(msg))
}

fn round_div_i128(n: i128, d: i128) -> i128 {
    let h = d / 2;
    if n >= 0 { (n + h) / d } else { -((-n + h) / d) }
}

fn is_canonical([x, y, z, w]: [i32; 4]) -> bool {
    !(w < 0 || (w == 0 && (x < 0 || (x == 0 && (y < 0 || (y == 0 && z < 0))))))
}

/// Packs a unit quaternion into smallest-three form (3 signed 16-bit lanes + 2-bit index tag).
pub fn pack_quat_s3(q: QuatFx) -> [u8; 8] {
    let mut c = q.components_q30();
    let drop_i = (1..4).fold(0, |m, i| {
        if c[i].unsigned_abs() > c[m].unsigned_abs() {
            i
        } else {
            m
        }
    });
    if c[drop_i] < 0 {
        c = c.map(|v| -v);
    }
    let mut out = [0u8; 8];
    for (s, i) in (0..4).filter(|&i| i != drop_i).enumerate() {
        let q15 = round_div_i128(i128::from(c[i]) * Q30_MAX_I16, Q30_INV_SQRT2)
            .clamp(-Q30_MAX_I16, Q30_MAX_I16) as i16;
        out[s * 2..s * 2 + 2].copy_from_slice(&q15.to_le_bytes());
    }
    out[6..8].copy_from_slice(&(drop_i as u16).to_le_bytes());
    out
}

/// Unpacks a smallest-three encoded quaternion using integer Q2.30 math and `u128::isqrt`.
pub fn unpack_quat_s3(raw: [u8; 8]) -> Result<QuatFx, Asset3dError> {
    let drop_i = usize::from(u16::from_le_bytes([raw[6], raw[7]]));
    ensure(drop_i < 4, "quat")?;
    let (mut kept, mut sum_sq) = ([0i32; 3], 0i128);
    for (slot, dst) in kept.iter_mut().enumerate() {
        let q15 = i16::from_le_bytes([raw[slot * 2], raw[slot * 2 + 1]]);
        ensure(q15 != i16::MIN, "quat")?;
        let v = round_div_i128(i128::from(q15) * Q30_INV_SQRT2, Q30_MAX_I16);
        sum_sq += v * v;
        *dst = v as i32;
    }
    ensure(sum_sq <= ONE_Q60, "quat")?;
    let mut c = [((ONE_Q60 - sum_sq) as u128).isqrt() as i32; 4];
    for (s, i) in (0..4).filter(|&i| i != drop_i).enumerate() {
        c[i] = kept[s];
    }
    if !is_canonical(c) {
        c = c.map(|v| -v);
    }
    QuatFx::from_q30_exact(c).ok_or_else(|| err("quat"))
}

pub(crate) fn enc_times(e: &mut Enc, times: &[u64]) {
    let gap_ok = |w: &[u64]| {
        w[1].checked_sub(w[0])
            .is_some_and(|d| u32::try_from(d).is_ok())
    };
    if !times.is_empty() && times.windows(2).all(gap_ok) {
        e.u8(0);
        e.u32(times.len() as u32);
        e.u64(times[0]);
        times.windows(2).for_each(|w| e.u32((w[1] - w[0]) as u32));
    } else {
        e.u8(1);
        e.vec(times, |e, &t| e.u64(t));
    }
}

pub(crate) fn dec_times(d: &mut Dec<'_>) -> Result<Vec<u64>, Asset3dError> {
    match d.u8()? {
        0 => {
            let n = d.u32()? as usize;
            if n == 0 {
                return Ok(Vec::new());
            }
            let need = (n - 1).checked_mul(4).and_then(|b| b.checked_add(8));
            ensure(need.is_some_and(|b| b <= d.0.len()), "count")?;
            let (mut cur, mut out) = (d.u64()?, Vec::with_capacity(n));
            out.push(cur);
            for _ in 1..n {
                cur = cur
                    .checked_add(u64::from(d.u32()?))
                    .ok_or_else(|| err("timestamp overflow"))?;
                out.push(cur);
            }
            Ok(out)
        }
        1 => d.vec(8, Dec::u64),
        _ => Err(err("timestamps")),
    }
}

pub fn encode_sim0(bundle: &L3dSimBundle) -> Vec<u8> {
    let mut e = Enc(Vec::with_capacity(256));
    e.0.extend_from_slice(&bundle.sim_fingerprint);
    enc_sim(&mut e, &bundle.sim);
    e.vec(&bundle.skins, enc_skin);
    e.vec(&bundle.clips, |e, c| enc_clip(e, c, true));
    e.u16(bundle.morph_count);
    e.vec(&bundle.default_morph_weights, |e, w| e.fx(*w));
    e.0
}

pub fn decode_sim0(bytes: &[u8]) -> Result<L3dSimBundle, Asset3dError> {
    let mut d = Dec(bytes);
    let sim_fingerprint = d.arr::<32>()?;
    let sim = dec_sim(&mut d)?;
    let skins = d.vec(56, dec_skin)?;
    let clips = d.vec(20, |d| dec_clip(d, true))?;
    let morph_count = d.u16()?;
    let default_morph_weights = d.vec(4, Dec::fx)?;
    ensure(d.0.is_empty(), "trailing")?;
    Ok(L3dSimBundle {
        sim_fingerprint,
        sim,
        skins,
        clips,
        morph_count,
        default_morph_weights,
    })
}

fn decode_l3d2_sim(bytes: &[u8]) -> Result<L3dSimBundle, Asset3dError> {
    ensure(
        bytes.len() >= L3D2_HEADER_LEN + L3D2_FOOTER_LEN,
        "truncated",
    )?;
    let mut d = Dec(bytes);
    ensure(d.arr::<4>()? == L3D2_MAGIC, "magic")?;
    ensure(
        d.u16()? == L3D2_VERSION && d.u16()? & !1 == 0,
        "header flags",
    )?;
    let _ = L3d2Profile::from_u8(d.u8()?)?;
    let count = usize::from(d.u8()?);
    ensure(count > 0 && count <= MAX_L3D2_CHUNKS, "chunk count")?;
    let (res, total) = (d.u16()?, d.u32()?);
    let (sim_fp, _, sim_sha256) = (d.arr::<32>()?, d.arr::<32>()?, d.arr::<32>()?);
    ensure(res == 0 && d.arr::<16>()? == [0u8; 16], "reserved")?;
    ensure(total as usize == bytes.len(), "length")?;
    let dir_end = L3D2_HEADER_LEN + count * L3D2_DIR_ENTRY_LEN;
    let body_end = bytes.len() - L3D2_FOOTER_LEN;
    ensure(dir_end <= body_end, "directory bounds")?;
    ensure(d.arr::<4>()? == *b"SIM0", "missing sim0")?;
    ensure(
        ChunkCodec::from_u8(d.u8()?)? == ChunkCodec::Raw,
        "sim0 codec",
    )?;
    let (align_log2, _flags) = (d.u8()?, d.u16()?);
    let (off, stored, raw, _crc) = (
        d.u32()? as usize,
        d.u32()? as usize,
        d.u32()? as usize,
        d.u32()?,
    );
    ensure(align_log2 <= 16 && d.u64()? == 0, "chunk align")?;
    ensure(raw <= MAX_RAW_CHUNK_BYTES && raw == stored, "raw len")?;
    let end = off
        .checked_add(stored)
        .ok_or_else(|| err("container overflow"))?;
    ensure(
        off.is_multiple_of(1usize << align_log2) && off >= dir_end && end <= body_end,
        "chunk bounds",
    )?;
    let sim_raw = &bytes[off..end];
    ensure(
        Sha256::digest(sim_raw).as_slice() == sim_sha256.as_slice(),
        "checksum",
    )?;
    let bundle = decode_sim0(sim_raw)?;
    ensure(bundle.sim_fingerprint == sim_fp, "sim fingerprint")?;
    Ok(bundle)
}

impl L3dSimBundle {
    pub fn decode(bytes: &[u8]) -> Result<Self, Asset3dError> {
        if bytes.len() >= 4 && bytes[..4] == L3D2_MAGIC {
            return decode_l3d2_sim(bytes);
        }
        let m = ModelAsset3d::decode_l3d(bytes)?;
        let (count, default_morph_weights) =
            m.submeshes.iter().fold((0usize, Vec::new()), |(c, w), s| {
                if s.morph_targets.len() > c {
                    (s.morph_targets.len(), s.default_morph_weights.clone())
                } else {
                    (c, w)
                }
            });
        let morph_count =
            u16::try_from(count).map_err(|_| Asset3dError::TooManyMorphTargets { count })?;
        Ok(L3dSimBundle {
            sim_fingerprint: m.fingerprint,
            sim: m.sim,
            skins: m.skins,
            clips: m.clips,
            morph_count,
            default_morph_weights,
        })
    }
}
