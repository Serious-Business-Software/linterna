use crate::accessor::ParsedGlb;
use crate::animation::{
    RawClipAsset3d, RawInterp3d, RawTangentData3d, RawTangents3d, RawTrack3d, RawTrackKind3d,
    SkinBindAsset3d, extract_skins, fx_word, turn_scale,
};
use crate::forward::AuthoredForward;
use crate::material::ImportDiagnostics;
use crate::wire::Asset3dError;
use fixed::{Fx, Ieee754Error, QuatFx, Vec3Fx, ieee754_u32_to_micros, ieee754_u32_to_q30};
use std::collections::BTreeMap;

fn read_norm(glb: &ParsedGlb<'_>, acc_idx: u32, one: i64) -> Result<Vec<i32>, Asset3dError> {
    let ct = glb.accessor(acc_idx)?.component_type;
    let raw = glb.read_accessor_bytes(acc_idx)?;
    let norm = |v: i64, d: i64| ((v * one + if v >= 0 { d / 2 } else { -(d / 2) }) / d) as i32;
    let fx = one == i64::from(Fx::ONE.0);
    let f_w = |w: u32| {
        if fx {
            fx_word(w).map(|v| v.0)
        } else {
            ieee754_u32_to_q30(w).map_err(|e| match e {
                Ieee754Error::Nan | Ieee754Error::Infinite => Asset3dError::NonFiniteVertex,
                Ieee754Error::OutOfRange => Asset3dError::DecimalOutOfRange(format!("0x{w:08x}")),
            })
        }
    };
    match ct {
        5126 => raw
            .chunks_exact(4)
            .map(|c| f_w(u32::from_le_bytes([c[0], c[1], c[2], c[3]])))
            .collect(),
        5120 => Ok(raw
            .iter()
            .map(|&b| norm(i64::from(b as i8), 127).max(-(one as i32)))
            .collect()),
        5121 => Ok(raw.iter().map(|&b| norm(i64::from(b), 255)).collect()),
        5122 => Ok(raw
            .chunks_exact(2)
            .map(|c| norm(i64::from(i16::from_le_bytes([c[0], c[1]])), 32767).max(-(one as i32)))
            .collect()),
        5123 => Ok(raw
            .chunks_exact(2)
            .map(|c| norm(i64::from(u16::from_le_bytes([c[0], c[1]])), 65535))
            .collect()),
        _ => Err(Asset3dError::InvalidSkin(
            "unsupported animation componentType",
        )),
    }
}

fn read_times(glb: &ParsedGlb<'_>, acc_idx: u32) -> Result<Vec<u64>, Asset3dError> {
    let acc = glb.accessor(acc_idx)?;
    if acc.kind != "SCALAR"
        || acc.component_type != 5126
        || acc.count == 0
        || acc.buffer_view.is_none()
    {
        return Err(Asset3dError::InvalidSkin(
            "sampler input must be non-empty SCALAR FLOAT with bufferView",
        ));
    }
    let mut times = Vec::with_capacity(acc.count as usize);
    for (i, w) in glb.read_f32_words(acc_idx)?.into_iter().enumerate() {
        let us = ieee754_u32_to_micros(w)
            .map_err(|_| Asset3dError::InvalidSkin("invalid keyframe time"))?;
        if i > 0 && us <= times[i - 1] {
            return Err(Asset3dError::NonIncreasingKeyTimes);
        }
        times.push(us);
    }
    Ok(times)
}

fn split_cubic<T: Copy>(items: &[T], stride: usize) -> (Vec<T>, Vec<T>, Vec<T>) {
    let (mut ins, mut vals, mut outs) = (Vec::new(), Vec::new(), Vec::new());
    for key in items.chunks_exact(stride * 3) {
        ins.extend_from_slice(&key[..stride]);
        vals.extend_from_slice(&key[stride..stride * 2]);
        outs.extend_from_slice(&key[stride * 2..]);
    }
    (ins, vals, outs)
}

fn tang(in_tangent: RawTangentData3d, out_tangent: RawTangentData3d) -> Option<RawTangents3d> {
    Some(RawTangents3d {
        in_tangent,
        out_tangent,
    })
}

fn turn_q30(fwd: AuthoredForward, [x, y, z, w]: [i32; 4]) -> [i32; 4] {
    match fwd {
        AuthoredForward::NegZ => [x, y, z, w],
        AuthoredForward::PosZ => [-x, y, -z, w],
        AuthoredForward::PosX => [z, y, -x, w],
        AuthoredForward::NegX => [-z, y, x, w],
    }
}

fn decode_channel_data(
    glb: &ParsedGlb<'_>,
    path: &str,
    out_acc: u32,
    exp: usize,
    cubic: bool,
    fwd: AuthoredForward,
) -> Result<Option<(RawTrackKind3d, Option<RawTangents3d>)>, Asset3dError> {
    let acc = glb.accessor(out_acc)?;
    match path {
        "translation" | "scale" => {
            if acc.kind != "VEC3" || acc.component_type != 5126 {
                return Err(Asset3dError::InvalidSkin("TRS output must be VEC3 FLOAT"));
            }
            if acc.count as usize != exp {
                return Err(Asset3dError::AnimOutputCountMismatch);
            }
            let is_scale = path == "scale";
            let mut vecs = Vec::with_capacity(exp);
            for c in glb.read_f32_words(out_acc)?.chunks_exact(3) {
                let v = Vec3Fx::new(fx_word(c[0])?, fx_word(c[1])?, fx_word(c[2])?);
                vecs.push(if is_scale {
                    turn_scale(fwd, v)
                } else {
                    fwd.rotate_vec3(v)
                });
            }
            let wrap = |v| {
                if is_scale {
                    RawTrackKind3d::Scale(v)
                } else {
                    RawTrackKind3d::Translation(v)
                }
            };
            if !cubic {
                return Ok(Some((wrap(vecs), None)));
            }
            let (i, v, o) = split_cubic(&vecs, 1);
            Ok(Some((
                wrap(v),
                tang(RawTangentData3d::Vec3(i), RawTangentData3d::Vec3(o)),
            )))
        }
        "rotation" => {
            if acc.kind != "VEC4" {
                return Err(Asset3dError::InvalidSkin("rotation output must be VEC4"));
            }
            if acc.count as usize != exp {
                return Err(Asset3dError::AnimOutputCountMismatch);
            }
            let raw: Vec<[i32; 4]> = read_norm(glb, out_acc, i64::from(QuatFx::ONE_Q30))?
                .chunks_exact(4)
                .map(|c| turn_q30(fwd, [c[0], c[1], c[2], c[3]]))
                .collect();
            let to_q = |v: Vec<[i32; 4]>| {
                v.into_iter()
                    .map(|q| QuatFx::from_q30_normalized(q[0], q[1], q[2], q[3]))
                    .collect()
            };
            if !cubic {
                return Ok(Some((RawTrackKind3d::Rotation(to_q(raw)), None)));
            }
            let (i, v, o) = split_cubic(&raw, 1);
            Ok(Some((
                RawTrackKind3d::Rotation(to_q(v)),
                tang(RawTangentData3d::Quat4(i), RawTangentData3d::Quat4(o)),
            )))
        }
        "weights" => {
            if acc.kind != "SCALAR" || acc.count == 0 || !(acc.count as usize).is_multiple_of(exp) {
                return Err(Asset3dError::AnimOutputCountMismatch);
            }
            let t_count = acc.count as usize / exp;
            if t_count > crate::morph::MAX_MORPH_TARGETS {
                return Err(Asset3dError::TooManyMorphTargets { count: t_count });
            }
            let targets = t_count as u16;
            let vals: Vec<Fx> = read_norm(glb, out_acc, i64::from(Fx::ONE.0))?
                .into_iter()
                .map(Fx)
                .collect();
            if !cubic {
                return Ok(Some((
                    RawTrackKind3d::Weights {
                        targets,
                        values: vals,
                    },
                    None,
                )));
            }
            let (i, v, o) = split_cubic(&vals, targets as usize);
            Ok(Some((
                RawTrackKind3d::Weights { targets, values: v },
                tang(RawTangentData3d::Weights(i), RawTangentData3d::Weights(o)),
            )))
        }
        _ => Ok(None),
    }
}

pub fn extract_skins_and_clips_with_diagnostics(
    glb: &ParsedGlb<'_>,
    forward: AuthoredForward,
    diag: &mut ImportDiagnostics,
) -> Result<(Vec<SkinBindAsset3d>, Vec<RawClipAsset3d>), Asset3dError> {
    let skins = extract_skins(glb, forward)?;
    let mut node_to_joint = BTreeMap::new();
    for sk in &glb.root.skins {
        for (ji, &n) in sk.joints.iter().enumerate() {
            node_to_joint.entry(n).or_insert(ji as u16);
        }
    }
    let mut clips = Vec::with_capacity(glb.root.animations.len());
    for (ai, anim) in glb.root.animations.iter().enumerate() {
        let name = anim.name.clone().unwrap_or_else(|| format!("clip_{ai}"));
        let (mut tracks, mut duration_us) = (Vec::new(), 0u64);
        for ch in &anim.channels {
            let smp = anim
                .samplers
                .get(ch.sampler as usize)
                .ok_or(Asset3dError::IndexOutOfBounds)?;
            let Some(tn) = ch.target.node else {
                diag.skipped_channels
                    .push(format!("{name}: missing target node"));
                continue;
            };
            let is_mesh = glb
                .root
                .nodes
                .get(tn as usize)
                .is_some_and(|n| n.mesh.is_some());
            let joint = match (node_to_joint.get(&tn), ch.target.path.as_str(), is_mesh) {
                (Some(&j), _, _) => j,
                (None, "weights", true) => 0,
                _ => {
                    diag.skipped_channels
                        .push(format!("{name}: skipped node {tn}"));
                    continue;
                }
            };
            let interp = match smp.interpolation.as_deref() {
                None | Some("LINEAR") => RawInterp3d::Linear,
                Some("STEP") => RawInterp3d::Step,
                Some("CUBICSPLINE") => RawInterp3d::CubicSpline,
                Some(_) => return Err(Asset3dError::InvalidSkin("unsupported interpolation")),
            };
            let times_us = read_times(glb, smp.input)?;
            duration_us = duration_us.max(*times_us.last().unwrap_or(&0));
            let cubic = interp == RawInterp3d::CubicSpline;
            let exp = times_us.len() * if cubic { 3 } else { 1 };
            let Some((values, tangents)) =
                decode_channel_data(glb, &ch.target.path, smp.output, exp, cubic, forward)?
            else {
                diag.skipped_channels
                    .push(format!("{name}: skipped path {}", ch.target.path));
                continue;
            };
            tracks.push(RawTrack3d {
                joint,
                interp,
                times_us,
                values,
                tangents,
            });
        }
        clips.push(RawClipAsset3d {
            name,
            duration_us,
            tracks,
            events: Vec::new(),
        });
    }
    Ok((skins, clips))
}

pub fn extract_skins_and_clips(
    glb: &ParsedGlb<'_>,
    forward: AuthoredForward,
) -> Result<(Vec<SkinBindAsset3d>, Vec<RawClipAsset3d>), Asset3dError> {
    let mut diag = ImportDiagnostics::default();
    extract_skins_and_clips_with_diagnostics(glb, forward, &mut diag)
}
