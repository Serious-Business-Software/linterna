use crate::data::{Bone3dId, Skel3dError};
use assets3d::{MAX_MORPH_TARGETS, RawClipAsset3d, RawInterp3d, RawTangentData3d, RawTrackKind3d};
use fixed::{Fx, QuatFx, Vec3Fx};
use game::StateHasher;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Interp3d {
    Step,
    Linear,
    CubicSpline,
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Event3dId(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventKey3d {
    pub time_us: u64,
    pub event: Event3dId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoneTrs3d {
    #[serde(with = "game::serde_vec3")]
    pub pos: Vec3Fx,
    #[serde(with = "game::serde_quat")]
    pub rot: QuatFx,
    #[serde(with = "game::serde_vec3")]
    pub scale: Vec3Fx,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrackValues3d {
    Translation(Vec<Vec3Fx>),
    Rotation(Vec<QuatFx>),
    Scale(Vec<Vec3Fx>),
    Weights { targets: u16, values: Vec<Fx> },
}

impl Serialize for TrackValues3d {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let v3 = |l: &[Vec3Fx]| l.iter().map(|c| [c.x.0, c.y.0, c.z.0]).collect::<Vec<_>>();
        match self {
            Self::Translation(v) => (0u8, v3(v)).serialize(s),
            Self::Rotation(v) => (
                1u8,
                v.iter().map(|q| q.components_q30()).collect::<Vec<_>>(),
            )
                .serialize(s),
            Self::Scale(v) => (2u8, v3(v)).serialize(s),
            Self::Weights { targets, values } => (
                3u8,
                *targets,
                values.iter().map(|x| x.0).collect::<Vec<_>>(),
            )
                .serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for TrackValues3d {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Dto {
            V3(u8, Vec<[i32; 3]>),
            Q4(u8, Vec<[i32; 4]>),
            W(u8, u16, Vec<i32>),
        }
        let mk_v3 = |l: Vec<[i32; 3]>| {
            l.into_iter()
                .map(|[x, y, z]| Vec3Fx::new(Fx(x), Fx(y), Fx(z)))
                .collect()
        };
        match Dto::deserialize(d)? {
            Dto::V3(0, v) => Ok(Self::Translation(mk_v3(v))),
            Dto::V3(2, v) => Ok(Self::Scale(mk_v3(v))),
            Dto::Q4(1, v) => Ok(Self::Rotation(
                v.into_iter()
                    .map(|c| QuatFx::from_q30_exact(c).ok_or_else(|| D::Error::custom("bad quat")))
                    .collect::<Result<_, _>>()?,
            )),
            Dto::W(3, targets, values) => Ok(Self::Weights {
                targets,
                values: values.into_iter().map(Fx).collect(),
            }),
            _ => Err(D::Error::custom("invalid TrackValues3d")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tangents3d {
    Vec3([Vec<Vec3Fx>; 2]),
    Quat([Vec<[i32; 4]>; 2]),
    Weights([Vec<Fx>; 2]),
}

impl Serialize for Tangents3d {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let v3 = |p: &[Vec<Vec3Fx>; 2]| {
            p.each_ref()
                .map(|l| l.iter().map(|c| [c.x.0, c.y.0, c.z.0]).collect::<Vec<_>>())
        };
        match self {
            Self::Vec3(p) => (0u8, v3(p)).serialize(s),
            Self::Quat(p) => (1u8, p).serialize(s),
            Self::Weights(p) => (
                2u8,
                p.each_ref()
                    .map(|l| l.iter().map(|x| x.0).collect::<Vec<_>>()),
            )
                .serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for Tangents3d {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Dto {
            V3(u8, [Vec<[i32; 3]>; 2]),
            Q4(u8, [Vec<[i32; 4]>; 2]),
            W(u8, [Vec<i32>; 2]),
        }
        match Dto::deserialize(d)? {
            Dto::V3(0, [a, b]) => {
                let cv = |l: Vec<[i32; 3]>| {
                    l.into_iter()
                        .map(|[x, y, z]| Vec3Fx::new(Fx(x), Fx(y), Fx(z)))
                        .collect()
                };
                Ok(Self::Vec3([cv(a), cv(b)]))
            }
            Dto::Q4(1, p) => Ok(Self::Quat(p)),
            Dto::W(2, [a, b]) => Ok(Self::Weights([
                a.into_iter().map(Fx).collect(),
                b.into_iter().map(Fx).collect(),
            ])),
            _ => Err(D::Error::custom("invalid Tangents3d")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Track3d {
    pub bone: Bone3dId,
    pub interp: Interp3d,
    pub times_us: Vec<u64>,
    pub values: TrackValues3d,
    pub tangents: Option<Tangents3d>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipData3d {
    pub name: String,
    pub duration_us: u64,
    pub tracks: Vec<Track3d>,
    pub events: Vec<EventKey3d>,
}

impl ClipData3d {
    pub fn from_raw(
        raw: &RawClipAsset3d,
        map_joint: &dyn Fn(u16) -> Option<Bone3dId>,
        intern_event: &mut dyn FnMut(&str) -> Event3dId,
    ) -> Result<Self, Skel3dError> {
        let mut tracks = Vec::with_capacity(raw.tracks.len());
        for tr in &raw.tracks {
            let n = tr.times_us.len();
            if n == 0 || tr.times_us.windows(2).any(|w| w[1] < w[0]) {
                return Err(Skel3dError::InvalidTrack);
            }
            let interp = match tr.interp {
                RawInterp3d::Step => Interp3d::Step,
                RawInterp3d::Linear => Interp3d::Linear,
                RawInterp3d::CubicSpline => Interp3d::CubicSpline,
            };
            let bone = match tr.values {
                RawTrackKind3d::Weights { .. } => Bone3dId(0),
                _ => map_joint(tr.joint).ok_or(Skel3dError::InvalidTrack)?,
            };
            let tangents = match (
                interp,
                tr.tangents
                    .as_ref()
                    .map(|t| (&t.in_tangent, &t.out_tangent)),
                &tr.values,
            ) {
                (
                    Interp3d::CubicSpline,
                    Some((RawTangentData3d::Vec3(a), RawTangentData3d::Vec3(b))),
                    RawTrackKind3d::Translation(_) | RawTrackKind3d::Scale(_),
                ) if a.len() == n && b.len() == n => Some(Tangents3d::Vec3([a.clone(), b.clone()])),
                (
                    Interp3d::CubicSpline,
                    Some((RawTangentData3d::Quat4(a), RawTangentData3d::Quat4(b))),
                    RawTrackKind3d::Rotation(_),
                ) if a.len() == n && b.len() == n => Some(Tangents3d::Quat([a.clone(), b.clone()])),
                (
                    Interp3d::CubicSpline,
                    Some((RawTangentData3d::Weights(a), RawTangentData3d::Weights(b))),
                    RawTrackKind3d::Weights { targets, .. },
                ) if a.len() == n * usize::from(*targets)
                    && b.len() == n * usize::from(*targets) =>
                {
                    Some(Tangents3d::Weights([a.clone(), b.clone()]))
                }
                (Interp3d::CubicSpline, _, _) => return Err(Skel3dError::InvalidTrack),
                _ => None,
            };
            let values = match &tr.values {
                RawTrackKind3d::Translation(v) if v.len() == n => {
                    TrackValues3d::Translation(v.clone())
                }
                RawTrackKind3d::Scale(v) if v.len() == n => TrackValues3d::Scale(v.clone()),
                RawTrackKind3d::Rotation(v) if v.len() == n => TrackValues3d::Rotation(v.clone()),
                RawTrackKind3d::Weights { targets, values }
                    if *targets > 0
                        && usize::from(*targets) <= MAX_MORPH_TARGETS
                        && values.len() == n * usize::from(*targets) =>
                {
                    TrackValues3d::Weights {
                        targets: *targets,
                        values: values.clone(),
                    }
                }
                _ => return Err(Skel3dError::InvalidTrack),
            };
            tracks.push(Track3d {
                bone,
                interp,
                times_us: tr.times_us.clone(),
                values,
                tangents,
            });
        }
        let mut raw_ev: Vec<_> = raw
            .events
            .iter()
            .map(|e| (e.time_us, e.name.as_str()))
            .collect();
        raw_ev.sort();
        let events = raw_ev
            .into_iter()
            .map(|(time_us, n)| EventKey3d {
                time_us,
                event: intern_event(n),
            })
            .collect();
        Ok(Self {
            name: raw.name.clone(),
            duration_us: raw.duration_us,
            tracks,
            events,
        })
    }

    pub fn sample(&self, time_us: u64, out_local: &mut [BoneTrs3d], out_morphs: &mut [Fx]) {
        for tr in &self.tracks {
            let Some((i0, i1, s, dt)) = find_segment(&tr.times_us, time_us, tr.interp) else {
                continue;
            };
            match &tr.values {
                TrackValues3d::Translation(v) => {
                    if let Some(b) = out_local.get_mut(usize::from(tr.bone.0)) {
                        b.pos = eval_vec3(v, tr.tangents.as_ref(), i0, i1, s, dt);
                    }
                }
                TrackValues3d::Scale(v) => {
                    if let Some(b) = out_local.get_mut(usize::from(tr.bone.0)) {
                        b.scale = eval_vec3(v, tr.tangents.as_ref(), i0, i1, s, dt);
                    }
                }
                TrackValues3d::Rotation(v) => {
                    if let Some(b) = out_local.get_mut(usize::from(tr.bone.0)) {
                        b.rot = eval_quat(v, tr.tangents.as_ref(), i0, i1, s, dt);
                    }
                }
                TrackValues3d::Weights { targets, values } => {
                    let tc = usize::from(*targets);
                    for (k, dst) in out_morphs.iter_mut().take(tc).enumerate() {
                        let (a, b) = (values[i0 * tc + k], values[i1 * tc + k]);
                        *dst = match tr.tangents {
                            Some(Tangents3d::Weights(ref t)) if i0 != i1 => {
                                hermite_fx(a, t[1][i0 * tc + k], b, t[0][i1 * tc + k], s, dt)
                            }
                            _ => a.add_sat(b.sub_sat(a).mul_sat(s)),
                        };
                    }
                }
            }
        }
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        h.write_u32((self.duration_us >> 32) as u32);
        h.write_u32(self.duration_us as u32);
        h.write_u32(self.tracks.len() as u32);
        h.write_u32(self.events.len() as u32);
        for e in &self.events {
            h.write_u32((e.time_us >> 32) as u32);
            h.write_u32(e.time_us as u32);
            h.write_u32(u32::from(e.event.0));
        }
    }
}

fn find_segment(times: &[u64], t: u64, interp: Interp3d) -> Option<(usize, usize, Fx, Fx)> {
    let last = times.len().checked_sub(1)?;
    if t <= times[0] {
        return Some((0, 0, Fx::ZERO, Fx::ZERO));
    }
    if t >= times[last] {
        return Some((last, last, Fx::ZERO, Fx::ZERO));
    }
    let i = times.partition_point(|&tk| tk <= t) - 1;
    if matches!(interp, Interp3d::Step) || times[i + 1] == times[i] {
        return Some((i, i, Fx::ZERO, Fx::ZERO));
    }
    let dt = times[i + 1] - times[i];
    let s = Fx(
        (((u128::from(t - times[i]) << 16) + u128::from(dt / 2)) / u128::from(dt)).min(65_536)
            as i32,
    );
    let dt_sec = Fx(((u128::from(dt) << 16) / 1_000_000).min(i32::MAX as u128) as i32);
    Some((i, i + 1, s, dt_sec))
}

fn hermite_w(s: Fx) -> (Fx, Fx, Fx, Fx) {
    let (s2, s3) = (s.mul_sat(s), s.mul_sat(s).mul_sat(s));
    let (d2, d3) = (s3.mul_sat(Fx::from_int(2)), s2.mul_sat(Fx::from_int(3)));
    (
        d2.sub_sat(d3).add_sat(Fx::ONE),
        s3.sub_sat(s2.mul_sat(Fx::from_int(2))).add_sat(s),
        d3.sub_sat(d2),
        s3.sub_sat(s2),
    )
}

fn hermite_fx(v0: Fx, m0: Fx, v1: Fx, m1: Fx, s: Fx, dt: Fx) -> Fx {
    let (h00, h10, h01, h11) = hermite_w(s);
    v0.mul_sat(h00)
        .add_sat(m0.mul_sat(dt).mul_sat(h10))
        .add_sat(v1.mul_sat(h01))
        .add_sat(m1.mul_sat(dt).mul_sat(h11))
}

fn eval_vec3(
    v: &[Vec3Fx],
    tan: Option<&Tangents3d>,
    i0: usize,
    i1: usize,
    s: Fx,
    dt: Fx,
) -> Vec3Fx {
    if i0 == i1 {
        return v[i0];
    }
    match tan {
        Some(Tangents3d::Vec3([it, ot])) => Vec3Fx::new(
            hermite_fx(v[i0].x, ot[i0].x, v[i1].x, it[i1].x, s, dt),
            hermite_fx(v[i0].y, ot[i0].y, v[i1].y, it[i1].y, s, dt),
            hermite_fx(v[i0].z, ot[i0].z, v[i1].z, it[i1].z, s, dt),
        ),
        _ => v[i0].add_sat(v[i1].sub_sat(v[i0]).scale_sat(s)),
    }
}

fn eval_quat(
    v: &[QuatFx],
    tan: Option<&Tangents3d>,
    i0: usize,
    i1: usize,
    s: Fx,
    dt: Fx,
) -> QuatFx {
    if i0 == i1 {
        return v[i0];
    }
    match tan {
        Some(Tangents3d::Quat([it, ot])) => {
            let (h00, h10, h01, h11) = hermite_w(s);
            let (w10, w11) = (h10.mul_sat(dt), h11.mul_sat(dt));
            let (a, b) = (v[i0].components_q30(), v[i1].components_q30());
            let c: [i128; 4] = std::array::from_fn(|k| {
                i128::from(a[k]) * i128::from(h00.0)
                    + i128::from(ot[i0][k]) * i128::from(w10.0)
                    + i128::from(b[k]) * i128::from(h01.0)
                    + i128::from(it[i1][k]) * i128::from(w11.0)
            });
            let peak = c.iter().map(|x| x.unsigned_abs()).max().unwrap_or(0);
            let sh = (128 - peak.leading_zeros()).saturating_sub(30);
            QuatFx::from_q30_normalized(
                (c[0] >> sh) as i32,
                (c[1] >> sh) as i32,
                (c[2] >> sh) as i32,
                (c[3] >> sh) as i32,
            )
        }
        _ => v[i0].slerp(v[i1], s),
    }
}
