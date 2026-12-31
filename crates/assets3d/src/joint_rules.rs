//! How far the joints of a model bend and which of its bones swing: the chunk `JNTR`, as `docs/joint-rules-format.md` has
//! it (joint limits and springs contract, JSP-31 to JSP-36).

use crate::animation::MAX_SKIN_JOINTS;
use crate::l3d::Enc;
use crate::l3d_dec::Dec;
use crate::l3d2::L3dView;
use crate::l3d2_meta::ensure;
use crate::verts::L3D_MAGIC;
use crate::{Asset3dError, Asset3dError::InvalidL3d};
use fixed::{Angle, Fx, QuatFx, Vec3Fx};

/// The name of the chunk. Readers that do not know it skip it.
pub const JOINT_RULES_TAG: [u8; 4] = *b"JNTR";
/// The version of the chunk, which has its own because the rest of a pack does not depend on it.
const VERSION: u16 = 1;
const HEAD_LEN: u64 = 16;
const LIMIT_LEN: u64 = 72;
const SPRING_LEN: u64 = 44;

/// The limits and springs of a model's first skin. Both lists are in rising order of their joints.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JointRules3d {
    /// How many joints the skin has.
    pub joints: u32,
    pub limits: Vec<LimitRule3d>,
    pub springs: Vec<SpringRule3d>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitRule3d {
    pub joint: u16,
    pub from: RuleFrom3d,
    pub kind: LimitKind3d,
}

/// Where the angles of a limit count from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RuleFrom3d {
    #[default]
    Rest,
    /// A rotation of the joint in its parent.
    Rotation(QuatFx),
    /// Where the bone points this way, in the parent's axes. `ZERO` is the way from the parent to the joint.
    Straight(Vec3Fx),
}

/// The numbers of a limit. Directions are in the joint's own axes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitKind3d {
    Hinge {
        axis: Vec3Fx,
        min: Angle,
        max: Angle,
    },
    Cone {
        axis: Vec3Fx,
        center: Vec3Fx,
        swing: Angle,
        /// A direction in which the cone is as wide as this and not as `swing`.
        side: Option<(Vec3Fx, Angle)>,
        twist_min: Angle,
        twist_max: Angle,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpringRule3d {
    pub joint: u16,
    /// Where the bone ends, in its own space. `ZERO` asks the skeleton.
    pub tail: Vec3Fx,
    pub hertz: Fx,
    pub damping: Fx,
    pub gravity: Fx,
    pub drag: Fx,
    pub parent_drag: Fx,
    pub max_angle: Angle,
    pub max_twist: Angle,
}

/// Whether two directions are more than about a degree and a half off one line.
fn apart(a: Vec3Fx, b: Vec3Fx) -> bool {
    let (Some(a), Some(b)) = (a.normalize_q30(), b.normalize_q30()) else {
        return false;
    };
    let [a, b] = [a, b].map(|v| v.map(i64::from));
    let part = |i: usize, k: usize| ((a[i] * b[k] - a[k] * b[i]) >> 30).pow(2);
    (part(1, 2) + part(2, 0) + part(0, 1)) >> 48 >= 3
}

fn check_ends(min: Angle, max: Angle) -> Result<(), &'static str> {
    // Half a turn is both -180 and 180 degrees.
    let ordered = max == Angle::HALF_TURN || min.0 as i32 <= max.0 as i32;
    ordered
        .then_some(())
        .ok_or("the lower end is above the upper one")
}

impl LimitRule3d {
    pub(crate) fn check(&self) -> Result<(), &'static str> {
        let no_length = "a direction of length 0";
        match self.kind {
            LimitKind3d::Hinge { axis, min, max } => {
                (axis != Vec3Fx::ZERO).then_some(()).ok_or(no_length)?;
                check_ends(min, max)
            }
            LimitKind3d::Cone {
                axis,
                center,
                swing,
                side,
                twist_min,
                twist_max,
            } => {
                let (side, across) = side.unwrap_or((Vec3Fx::X, Angle::ZERO));
                let all = [axis, center, side].iter().all(|&v| v != Vec3Fx::ZERO);
                all.then_some(()).ok_or(no_length)?;
                if swing.max(across) > Angle::HALF_TURN {
                    return Err("a swing above 180 degrees");
                }
                if matches!(self.kind, LimitKind3d::Cone { side: Some(_), .. })
                    && !apart(side, center)
                {
                    return Err("a side that runs along the middle of the cone");
                }
                check_ends(twist_min, twist_max)
            }
        }
    }
}

impl SpringRule3d {
    pub(crate) fn check(&self) -> Result<(), &'static str> {
        let within = |v: Fx, low: Fx, high: Fx| (low..=high).contains(&v);
        let whole = Fx::from_int;
        let checks = [
            (
                within(self.hertz, Fx::ratio(1, 10), whole(20)),
                "hertz is not from 0.1 to 20",
            ),
            (
                within(self.damping, Fx::ratio(1, 20), whole(4)),
                "damping is not from 0.05 to 4",
            ),
            (
                within(self.gravity, whole(-200), whole(200)),
                "gravity is not from -200 to 200",
            ),
            (
                within(self.drag, Fx::ZERO, Fx::ONE),
                "drag is not from 0 to 1",
            ),
            (
                within(self.parent_drag, Fx::ZERO, Fx::ONE),
                "parent_drag is not from 0 to 1",
            ),
            (
                self.max_angle <= Angle::HALF_TURN,
                "max_angle is above 180 degrees",
            ),
            (
                self.max_twist <= Angle::HALF_TURN,
                "max_twist is above 180 degrees",
            ),
        ];
        let wrong = checks.iter().find(|(good, _)| !good);
        wrong.map_or(Ok(()), |(_, why)| Err(why))
    }
}

impl JointRules3d {
    pub fn is_empty(&self) -> bool {
        self.limits.is_empty() && self.springs.is_empty()
    }

    fn check(&self) -> Result<(), Asset3dError> {
        let count = self.joints as usize;
        ensure((1..=MAX_SKIN_JOINTS).contains(&count), "joint rule count")?;
        let limits: Vec<u16> = self.limits.iter().map(|l| l.joint).collect();
        let springs: Vec<u16> = self.springs.iter().map(|s| s.joint).collect();
        for list in [limits, springs] {
            ensure(list.windows(2).all(|w| w[0] < w[1]), "joint rule order")?;
            let there = list.last().is_none_or(|&j| u32::from(j) < self.joints);
            ensure(there, "joint rule of no joint")?;
        }
        self.limits
            .iter()
            .try_for_each(LimitRule3d::check)
            .map_err(InvalidL3d)?;
        self.springs
            .iter()
            .try_for_each(SpringRule3d::check)
            .map_err(InvalidL3d)
    }

    /// The bytes of the chunk.
    pub fn encode(&self) -> Result<Vec<u8>, Asset3dError> {
        self.check()?;
        let mut e = Enc(Vec::new());
        e.u16(VERSION);
        e.u16(0);
        for n in [
            self.joints,
            self.limits.len() as u32,
            self.springs.len() as u32,
        ] {
            e.u32(n);
        }
        for l in &self.limits {
            enc_limit(&mut e, l);
        }
        for s in &self.springs {
            e.u16(s.joint);
            e.u16(0);
            e.vec3(s.tail);
            [s.hertz, s.damping, s.gravity, s.drag, s.parent_drag]
                .into_iter()
                .for_each(|v| e.fx(v));
            [s.max_angle, s.max_twist]
                .into_iter()
                .for_each(|a| e.u32(a.0));
        }
        Ok(e.0)
    }

    /// The rules in a packed `.l3d`, or none if it has none.
    pub fn decode(l3d: &[u8]) -> Result<Self, Asset3dError> {
        if l3d.starts_with(&L3D_MAGIC) {
            return Ok(Self::default());
        }
        L3dView::parse(l3d)?.joint_rules()
    }

    fn read(raw: &[u8]) -> Result<Self, Asset3dError> {
        let mut d = Dec(raw);
        ensure(d.u16()? == VERSION, "joint rule version")?;
        ensure(d.u16()? == 0, "joint rule reserved")?;
        let [joints, limits, springs] = [d.u32()?, d.u32()?, d.u32()?];
        // Nothing is reserved for more than the bytes that are there.
        let want = HEAD_LEN + LIMIT_LEN * u64::from(limits) + SPRING_LEN * u64::from(springs);
        ensure(want == raw.len() as u64, "joint rule length")?;
        let rules = Self {
            joints,
            limits: (0..limits)
                .map(|_| dec_limit(&mut d))
                .collect::<Result<_, _>>()?,
            springs: (0..springs)
                .map(|_| dec_spring(&mut d))
                .collect::<Result<_, _>>()?,
        };
        rules.check()?;
        Ok(rules)
    }
}

impl L3dView<'_> {
    /// The limits and springs of the model's joints, or none if the pack has none.
    pub fn joint_rules(&self) -> Result<JointRules3d, Asset3dError> {
        match self.chunk_entry(JOINT_RULES_TAG) {
            Some(_) => JointRules3d::read(&self.chunk_bytes(JOINT_RULES_TAG)?),
            None => Ok(JointRules3d::default()),
        }
    }
}

fn enc_limit(e: &mut Enc, l: &LimitRule3d) {
    let zero = Vec3Fx::ZERO;
    let (kind, dirs, angles) = match l.kind {
        LimitKind3d::Hinge { axis, min, max } => {
            (0, [axis, zero, zero], [min, max, Angle::ZERO, Angle::ZERO])
        }
        LimitKind3d::Cone {
            axis,
            center,
            swing,
            side,
            twist_min,
            twist_max,
        } => {
            let (kind, (side, across)) = (1 + u8::from(side.is_some()), side.unwrap_or_default());
            (
                kind,
                [axis, center, side],
                [twist_min, twist_max, swing, across],
            )
        }
    };
    let (from, start) = match l.from {
        RuleFrom3d::Rest => (0, [0; 4]),
        RuleFrom3d::Rotation(q) => (1, q.components_q30()),
        RuleFrom3d::Straight(v) => (2, [v.x.0, v.y.0, v.z.0, 0]),
    };
    e.u16(l.joint);
    e.u8(kind);
    e.u8(from);
    start.into_iter().for_each(|c| e.i32(c));
    dirs.into_iter().for_each(|v| e.vec3(v));
    angles.into_iter().for_each(|a| e.u32(a.0));
}

fn dec_limit(d: &mut Dec<'_>) -> Result<LimitRule3d, Asset3dError> {
    let (joint, kind, from) = (d.u16()?, d.u8()?, d.u8()?);
    let start = [d.i32()?, d.i32()?, d.i32()?, d.i32()?];
    let [axis, center, side] = [d.vec3()?, d.vec3()?, d.vec3()?];
    let [min, max, swing, across] = [d.u32()?, d.u32()?, d.u32()?, d.u32()?].map(Angle);
    let from = match (from, start) {
        (0, [0, 0, 0, 0]) => RuleFrom3d::Rest,
        (1, q) => RuleFrom3d::Rotation(QuatFx::from_q30_exact(q).ok_or(InvalidL3d("quat"))?),
        (2, [x, y, z, 0]) => RuleFrom3d::Straight(Vec3Fx::new(Fx(x), Fx(y), Fx(z))),
        _ => return Err(InvalidL3d("joint rule start")),
    };
    let one_width = (side, across) == (Vec3Fx::ZERO, Angle::ZERO);
    let kind = match kind {
        0 if one_width && (center, swing) == (Vec3Fx::ZERO, Angle::ZERO) => {
            LimitKind3d::Hinge { axis, min, max }
        }
        1 | 2 if one_width || kind == 2 => LimitKind3d::Cone {
            axis,
            center,
            swing,
            side: (kind == 2).then_some((side, across)),
            twist_min: min,
            twist_max: max,
        },
        _ => return Err(InvalidL3d("joint rule kind")),
    };
    Ok(LimitRule3d { joint, from, kind })
}

fn dec_spring(d: &mut Dec<'_>) -> Result<SpringRule3d, Asset3dError> {
    let joint = d.u16()?;
    ensure(d.u16()? == 0, "joint rule reserved")?;
    Ok(SpringRule3d {
        joint,
        tail: d.vec3()?,
        hertz: d.fx()?,
        damping: d.fx()?,
        gravity: d.fx()?,
        drag: d.fx()?,
        parent_drag: d.fx()?,
        max_angle: Angle(d.u32()?),
        max_twist: Angle(d.u32()?),
    })
}
