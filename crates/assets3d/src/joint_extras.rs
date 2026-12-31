//! Limits, springs and colliders in the extras of a glTF file's joints, as `docs/joint-rules-format.md` has them (JSP-34 and JSP-50).

use crate::body_rules::{BodyRules3d, ColliderRule3d, FeelRule3d};
use crate::forward::{AuthoredForward, resolve_forward};
use crate::joint_rules::{JointRules3d, LimitKind3d, LimitRule3d, RuleFrom3d, SpringRule3d};
use crate::schema::{GlbCollider, GlbLinternaExtras, JsonDecimal};
use crate::{Asset3dError, parse_and_validate_glb};
use fixed::{Angle, Fx, QuatFx, Vec3Fx};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::value::RawValue;

pub(crate) type Three = [JsonDecimal; 3];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LimitExtras {
    kind: String,
    axis: Three,
    min: Option<JsonDecimal>,
    max: Option<JsonDecimal>,
    swing: Option<JsonDecimal>,
    twist: Option<[JsonDecimal; 2]>,
    center: Option<Three>,
    side: Option<Three>,
    side_swing: Option<JsonDecimal>,
    straight: Option<Three>,
    from: Option<[JsonDecimal; 4]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpringExtras {
    tail: Option<Three>,
    hertz: Option<JsonDecimal>,
    damping: Option<JsonDecimal>,
    gravity: Option<JsonDecimal>,
    drag: Option<JsonDecimal>,
    parent_drag: Option<JsonDecimal>,
    max_angle: Option<JsonDecimal>,
    max_twist: Option<JsonDecimal>,
    radius: Option<JsonDecimal>,
    groups: Option<Vec<u32>>,
    wind: Option<JsonDecimal>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ColliderExtras {
    radius: JsonDecimal,
    from: Option<Three>,
    to: Option<Three>,
    groups: Option<Vec<u32>>,
}

pub(crate) fn read<T: DeserializeOwned>(raw: &RawValue) -> Result<T, String> {
    serde_json::from_str(raw.get()).map_err(|e| e.to_string())
}

pub(crate) fn number(name: &str, v: &JsonDecimal) -> Result<Fx, String> {
    v.to_fx().map_err(|e| format!("{name}: {e}"))
}

/// Degrees from `least` to 180 as the nearest [`Angle`].
pub(crate) fn angle(name: &str, v: &JsonDecimal, least: i64) -> Result<Angle, String> {
    let turn = 1i64 << 32;
    let v = v.to_scaled(turn).map_err(|e| format!("{name}: {e}"))?;
    if !(least * turn..=180 * turn).contains(&v) {
        return Err(format!("{name} is not from {least} to 180 degrees"));
    }
    Ok(Angle((v + 180).div_euclid(360) as u32))
}

pub(crate) fn turned(name: &str, v: &Three, forward: AuthoredForward) -> Result<Vec3Fx, String> {
    let [x, y, z] = [
        number(name, &v[0])?,
        number(name, &v[1])?,
        number(name, &v[2])?,
    ];
    Ok(forward.rotate_vec3(Vec3Fx::new(x, y, z)))
}

/// A bit for each of the groups.
pub(crate) fn bits(groups: &[u32]) -> Result<u32, String> {
    groups.iter().try_fold(0, |bits, &g| {
        let bit = 1u32.checked_shl(g);
        let bit = bit.ok_or_else(|| format!("groups: {g} is not from 0 to 31"))?;
        Ok(bits | bit)
    })
}

fn rotation(v: &[JsonDecimal; 4], forward: AuthoredForward) -> Result<QuatFx, String> {
    let mut c = [0i32; 4];
    for (to, from) in c.iter_mut().zip(v) {
        *to = from.to_q30().map_err(|e| format!("from: {e}"))?;
    }
    let one = 1i128 << 60;
    let size: i128 = c.iter().map(|&c| i128::from(c).pow(2)).sum();
    if (size - one).abs() > one / 50 {
        return Err("from is not a rotation of length 1".into());
    }
    let turn = forward.turn_quat();
    let q = QuatFx::from_q30_normalized(c[0], c[1], c[2], c[3]);
    Ok(turn.mul(q).mul(turn.conjugate()))
}

impl LimitExtras {
    fn rule(&self, joint: u16, forward: AuthoredForward) -> Result<LimitRule3d, String> {
        let hinge = match self.kind.as_str() {
            "hinge" => true,
            "cone" => false,
            other => {
                return Err(format!(
                    "{other:?} is no kind of limit: \"hinge\" or \"cone\""
                ));
            }
        };
        let given = [
            ("min", self.min.is_some(), true),
            ("max", self.max.is_some(), true),
            ("swing", self.swing.is_some(), false),
            ("twist", self.twist.is_some(), false),
            ("center", self.center.is_some(), false),
            ("side", self.side.is_some(), false),
            ("side_swing", self.side_swing.is_some(), false),
        ];
        if let Some((name, ..)) = given.iter().find(|&&(_, is, of)| is && of != hinge) {
            return Err(format!("a {} has no {name}", self.kind));
        }
        let need = |name: &str, v: &Option<JsonDecimal>, least: i64| match v {
            Some(v) => angle(name, v, least),
            None => Err(format!("a {} needs {name}", self.kind)),
        };
        let axis = turned("axis", &self.axis, forward)?;
        let kind = if hinge {
            let (min, max) = (need("min", &self.min, -180)?, need("max", &self.max, -180)?);
            LimitKind3d::Hinge { axis, min, max }
        } else {
            let center = self.center.as_ref();
            let center = center.map(|v| turned("center", v, forward)).transpose()?;
            let side = match (&self.side, &self.side_swing) {
                (Some(v), Some(a)) => {
                    Some((turned("side", v, forward)?, angle("side_swing", a, 0)?))
                }
                (None, None) => None,
                _ => return Err("side and side_swing go together".into()),
            };
            let twist = |v: &[JsonDecimal; 2]| {
                Ok::<_, String>([angle("twist", &v[0], -180)?, angle("twist", &v[1], -180)?])
            };
            let twist = self.twist.as_ref().map(twist).transpose()?;
            let [twist_min, twist_max] = twist.unwrap_or([Angle::HALF_TURN; 2]);
            LimitKind3d::Cone {
                axis,
                center: center.unwrap_or(axis),
                swing: need("swing", &self.swing, 0)?,
                side,
                twist_min,
                twist_max,
            }
        };
        let from = match (&self.straight, &self.from) {
            (None, None) => RuleFrom3d::Rest,
            (Some(v), None) => RuleFrom3d::Straight(turned("straight", v, forward)?),
            (None, Some(q)) => RuleFrom3d::Rotation(rotation(q, forward)?),
            _ => return Err("straight and from do not go together".into()),
        };
        let rule = LimitRule3d { joint, from, kind };
        rule.check()?;
        Ok(rule)
    }
}

impl SpringExtras {
    fn rule(&self, joint: u16, forward: AuthoredForward) -> Result<SpringRule3d, String> {
        let or = |name: &str, v: &Option<JsonDecimal>, other: Fx| {
            v.as_ref().map_or(Ok(other), |v| number(name, v))
        };
        let turn = |name: &str, v: &Option<JsonDecimal>, other: i32| match v {
            Some(v) => angle(name, v, 0),
            None => Ok(Angle::from_degrees(other)),
        };
        let tail = self.tail.as_ref();
        let tail = tail.map(|v| turned("tail", v, forward)).transpose()?;
        // The values of `skel3d::SpringBone3d::new`.
        let rule = SpringRule3d {
            joint,
            tail: tail.unwrap_or(Vec3Fx::ZERO),
            hertz: or("hertz", &self.hertz, Fx::from_int(3))?,
            damping: or("damping", &self.damping, Fx::ratio(1, 2))?,
            gravity: or("gravity", &self.gravity, Fx::ZERO)?,
            drag: or("drag", &self.drag, Fx::ratio(1, 4))?,
            parent_drag: or("parent_drag", &self.parent_drag, Fx::ONE)?,
            max_angle: turn("max_angle", &self.max_angle, 60)?,
            max_twist: turn("max_twist", &self.max_twist, 0)?,
        };
        rule.check()?;
        Ok(rule)
    }

    /// What it feels, or none if that is nothing.
    fn feel(&self, joint: u16) -> Result<Option<FeelRule3d>, String> {
        let or_none = |name: &str, v: &Option<JsonDecimal>| {
            v.as_ref().map_or(Ok(Fx::ZERO), |v| number(name, v))
        };
        let feel = FeelRule3d {
            joint,
            radius: or_none("radius", &self.radius)?,
            groups: bits(self.groups.as_deref().unwrap_or_default())?,
            wind: or_none("wind", &self.wind)?,
        };
        feel.check()?;
        let any = feel.groups != 0 || feel.radius != Fx::ZERO || feel.wind != Fx::ZERO;
        Ok(any.then_some(feel))
    }
}

impl ColliderExtras {
    fn rule(&self, joint: u16, forward: AuthoredForward) -> Result<ColliderRule3d, String> {
        let from = self.from.as_ref().map(|v| turned("from", v, forward));
        let from = from.transpose()?.unwrap_or(Vec3Fx::ZERO);
        let to = self.to.as_ref().map(|v| turned("to", v, forward));
        let rule = ColliderRule3d {
            joint,
            from,
            to: to.transpose()?.unwrap_or(from),
            radius: number("radius", &self.radius)?,
            groups: bits(self.groups.as_deref().unwrap_or(&[0]))?,
        };
        rule.check()?;
        Ok(rule)
    }
}

/// One of them or a list.
fn colliders(raw: &RawValue) -> Result<Vec<ColliderExtras>, String> {
    if raw.get().starts_with('[') {
        read(raw)
    } else {
        Ok(vec![read(raw)?])
    }
}

impl JointRules3d {
    /// The limits and springs that the joints of a `.glb`'s first skin have in their extras.
    pub fn from_glb(bytes: &[u8]) -> Result<Self, Asset3dError> {
        Ok(BodyRules3d::from_glb(bytes)?.joints)
    }
}

impl BodyRules3d {
    /// The limits, springs and colliders that the joints of a `.glb`'s first skin have in their extras.
    pub fn from_glb(bytes: &[u8]) -> Result<Self, Asset3dError> {
        let root = parse_and_validate_glb(bytes)?.root;
        let forward = resolve_forward(&root)?;
        let joints = root.skins.first().map_or(&[][..], |s| &s.joints);
        let mut rules = Self::default();
        for (i, node) in (0u32..).zip(&root.nodes) {
            let extras = node.extras.as_ref().and_then(|e| e.linterna.as_ref());
            let Some(extras) = extras.filter(|e| {
                let collider = matches!(e.collider, Some(GlbCollider::Springs(_)));
                e.limit.is_some() || e.spring.is_some() || collider
            }) else {
                continue;
            };
            let joint = joints.iter().position(|&n| n == i);
            let joint = joint.and_then(|j| u16::try_from(j).ok());
            let none = || "is not a joint of the file's first skin".to_owned();
            let added = joint
                .ok_or_else(none)
                .and_then(|j| rules.add(j, extras, forward));
            added.map_err(|problem| Asset3dError::BadJointRule {
                joint: node.name.clone().unwrap_or_else(|| format!("node {i}")),
                problem,
            })?;
        }
        if !rules.is_empty() {
            rules.joints.joints = joints.len() as u32;
            rules.sort();
        }
        Ok(rules)
    }

    fn add(
        &mut self,
        joint: u16,
        extras: &GlbLinternaExtras,
        forward: AuthoredForward,
    ) -> Result<(), String> {
        if let Some(raw) = &extras.limit {
            let limit = read::<LimitExtras>(raw).and_then(|l| l.rule(joint, forward));
            self.joints
                .limits
                .push(limit.map_err(|e| format!("limit: {e}"))?);
        }
        if let Some(raw) = &extras.spring {
            let both = |s: SpringExtras| Ok((s.rule(joint, forward)?, s.feel(joint)?));
            let both = read(raw).and_then(both);
            let (spring, feel) = both.map_err(|e| format!("spring: {e}"))?;
            self.joints.springs.push(spring);
            self.feels.extend(feel);
        }
        if let Some(GlbCollider::Springs(raw)) = &extras.collider {
            let made = colliders(raw)
                .and_then(|list| list.iter().map(|c| c.rule(joint, forward)).collect());
            let made: Vec<ColliderRule3d> = made.map_err(|e: String| format!("collider: {e}"))?;
            self.colliders.extend(made);
        }
        Ok(())
    }
}
