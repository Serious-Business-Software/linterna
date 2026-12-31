//! The second version of the chunk `JNTR`: what `joint_rules` has, and the colliders on the joints and what the springs feel,
//! as `docs/joint-rules-format.md` has them (joint limits and springs contract, JSP-48 and JSP-49).

use crate::joint_rules::{HEAD_LEN, JOINT_RULES_TAG, JointRules3d, LIMIT_LEN, SPRING_LEN};
use crate::l3d_dec::Dec;
use crate::l3d2::L3dView;
use crate::l3d2_meta::ensure;
use crate::verts::L3D_MAGIC;
use crate::{Asset3dError, Asset3dError::InvalidL3d};
use fixed::{Fx, Vec3Fx};

/// The version of a chunk with colliders or feels. One without them keeps the bytes of the first.
const VERSION: u16 = 2;
const MORE_HEAD_LEN: u64 = 8;
const COLLIDER_LEN: u64 = 36;
const FEEL_LEN: u64 = 16;

/// A sphere or a capsule on a joint that pushes the ends of springs out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColliderRule3d {
    pub joint: u16,
    /// The middles of its two ends in the joint's own space. The same for a sphere.
    pub from: Vec3Fx,
    pub to: Vec3Fx,
    pub radius: Fx,
    /// A bit for each group that it is in.
    pub groups: u32,
}

/// What the spring of a joint feels of the world around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeelRule3d {
    /// A joint that has a spring.
    pub joint: u16,
    pub radius: Fx,
    /// A bit for each group of colliders that pushes it.
    pub groups: u32,
    pub wind: Fx,
}

/// All that a file says about how the joints of a model's first skin move. The colliders are in rising order of their joints,
/// of which one can have several, and so are the feels, one for a joint.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BodyRules3d {
    pub joints: JointRules3d,
    pub colliders: Vec<ColliderRule3d>,
    pub feels: Vec<FeelRule3d>,
}

/// Rules of either kind, for what takes both `&JointRules3d` and `&BodyRules3d`.
#[derive(Clone, Copy, Debug)]
pub struct RulesView3d<'a> {
    pub joints: &'a JointRules3d,
    pub colliders: &'a [ColliderRule3d],
    pub feels: &'a [FeelRule3d],
}

impl<'a> From<&'a JointRules3d> for RulesView3d<'a> {
    fn from(joints: &'a JointRules3d) -> Self {
        Self {
            joints,
            colliders: &[],
            feels: &[],
        }
    }
}

impl<'a> From<&'a BodyRules3d> for RulesView3d<'a> {
    fn from(rules: &'a BodyRules3d) -> Self {
        Self {
            joints: &rules.joints,
            colliders: &rules.colliders,
            feels: &rules.feels,
        }
    }
}

impl ColliderRule3d {
    pub(crate) fn check(&self) -> Result<(), &'static str> {
        let good = self.radius > Fx::ZERO;
        good.then_some(()).ok_or("radius is not above 0")
    }
}

impl FeelRule3d {
    pub(crate) fn check(&self) -> Result<(), &'static str> {
        if self.radius < Fx::ZERO {
            return Err("radius is below 0");
        }
        let good = (Fx::ZERO..=Fx::from_int(10)).contains(&self.wind);
        good.then_some(()).ok_or("wind is not from 0 to 10")
    }
}

impl RulesView3d<'_> {
    pub fn is_empty(&self) -> bool {
        self.joints.is_empty() && self.colliders.is_empty() && self.feels.is_empty()
    }

    fn check(&self) -> Result<(), Asset3dError> {
        self.joints.check()?;
        let (colliders, feels) = (self.colliders, self.feels);
        let rising = colliders.windows(2).all(|w| w[0].joint <= w[1].joint)
            && feels.windows(2).all(|w| w[0].joint < w[1].joint);
        ensure(rising, "joint rule order")?;
        let last = colliders.last().map(|c| c.joint);
        let there = last.is_none_or(|j| u32::from(j) < self.joints.joints);
        ensure(there, "joint rule of no joint")?;
        let springs = &self.joints.springs;
        let spring = |f: &FeelRule3d| springs.binary_search_by_key(&f.joint, |s| s.joint).is_ok();
        ensure(
            feels.iter().all(spring),
            "a joint that feels without a spring",
        )?;
        let good = colliders.iter().try_for_each(ColliderRule3d::check);
        good.and_then(|()| feels.iter().try_for_each(FeelRule3d::check))
            .map_err(InvalidL3d)
    }

    /// The bytes of the chunk, in the first version if that has room for all of it.
    pub fn encode(&self) -> Result<Vec<u8>, Asset3dError> {
        if self.colliders.is_empty() && self.feels.is_empty() {
            return self.joints.encode();
        }
        self.check()?;
        let more = [self.colliders.len() as u32, self.feels.len() as u32];
        let mut e = self.joints.write(VERSION, &more);
        for c in self.colliders {
            e.u16(c.joint);
            e.u16(0);
            e.vec3(c.from);
            e.vec3(c.to);
            e.fx(c.radius);
            e.u32(c.groups);
        }
        for f in self.feels {
            e.u16(f.joint);
            e.u16(0);
            e.fx(f.radius);
            e.u32(f.groups);
            e.fx(f.wind);
        }
        Ok(e.0)
    }
}

impl BodyRules3d {
    pub fn is_empty(&self) -> bool {
        RulesView3d::from(self).is_empty()
    }

    /// Puts all lists in the order of their joints. Several colliders of one joint stay in theirs.
    pub fn sort(&mut self) {
        self.joints.limits.sort_by_key(|l| l.joint);
        self.joints.springs.sort_by_key(|s| s.joint);
        self.colliders.sort_by_key(|c| c.joint);
        self.feels.sort_by_key(|f| f.joint);
    }

    /// The bytes of the chunk, in the first version if that has room for all of it.
    pub fn encode(&self) -> Result<Vec<u8>, Asset3dError> {
        RulesView3d::from(self).encode()
    }

    /// The rules in a packed `.l3d`, or none if it has none.
    pub fn decode(l3d: &[u8]) -> Result<Self, Asset3dError> {
        if l3d.starts_with(&L3D_MAGIC) {
            return Ok(Self::default());
        }
        L3dView::parse(l3d)?.body_rules()
    }

    fn read(raw: &[u8]) -> Result<Self, Asset3dError> {
        let mut d = Dec(raw);
        let version = d.u16()?;
        ensure((1..=VERSION).contains(&version), "joint rule version")?;
        ensure(d.u16()? == 0, "joint rule reserved")?;
        let head = [d.u32()?, d.u32()?, d.u32()?];
        let [_, limits, springs] = head.map(u64::from);
        let mut want = HEAD_LEN + LIMIT_LEN * limits + SPRING_LEN * springs;
        let [mut colliders, mut feels] = [0; 2];
        if version == VERSION {
            [colliders, feels] = [d.u32()?, d.u32()?];
            want +=
                MORE_HEAD_LEN + COLLIDER_LEN * u64::from(colliders) + FEEL_LEN * u64::from(feels);
            // So that the same rules always have the same bytes.
            ensure(
                colliders > 0 || feels > 0,
                "joint rule version without need",
            )?;
        }
        // Nothing is reserved for more than the bytes that are there.
        ensure(want == raw.len() as u64, "joint rule length")?;
        let rules = Self {
            joints: JointRules3d::read(&mut d, head)?,
            colliders: (0..colliders)
                .map(|_| dec_collider(&mut d))
                .collect::<Result<_, _>>()?,
            feels: (0..feels)
                .map(|_| dec_feel(&mut d))
                .collect::<Result<_, _>>()?,
        };
        RulesView3d::from(&rules).check()?;
        Ok(rules)
    }
}

impl L3dView<'_> {
    /// The limits and springs of the model's joints, or none if the pack has none.
    pub fn joint_rules(&self) -> Result<JointRules3d, Asset3dError> {
        Ok(self.body_rules()?.joints)
    }

    /// As [`Self::joint_rules`], with the colliders and what the springs feel.
    pub fn body_rules(&self) -> Result<BodyRules3d, Asset3dError> {
        match self.chunk_entry(JOINT_RULES_TAG) {
            Some(_) => BodyRules3d::read(&self.chunk_bytes(JOINT_RULES_TAG)?),
            None => Ok(BodyRules3d::default()),
        }
    }
}

fn dec_collider(d: &mut Dec<'_>) -> Result<ColliderRule3d, Asset3dError> {
    let joint = d.u16()?;
    ensure(d.u16()? == 0, "joint rule reserved")?;
    Ok(ColliderRule3d {
        joint,
        from: d.vec3()?,
        to: d.vec3()?,
        radius: d.fx()?,
        groups: d.u32()?,
    })
}

fn dec_feel(d: &mut Dec<'_>) -> Result<FeelRule3d, Asset3dError> {
    let joint = d.u16()?;
    ensure(d.u16()? == 0, "joint rule reserved")?;
    Ok(FeelRule3d {
        joint,
        radius: d.fx()?,
        groups: d.u32()?,
        wind: d.fx()?,
    })
}
