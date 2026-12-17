//! DragonBones mesh and polygon displays (rules 3, 18 and 31). Positions are flat `[x0, y0, x1, y1, ...]` lists in
//! the slot's y-down space. An unweighted mesh or a polygon is turned into the slot bone's y-up space by the
//! display's own transform. A weighted mesh lists, per vertex, a bone count and then a bone index and weight per
//! bone; with it come `slotPose`, the setup matrix taking the slot's space to the armature's, and `bonePose`, a
//! bone index and setup matrix per bone it uses (Flash order: `a b c d tx ty`, so a point maps to
//! `(a x + c y + tx, b x + d y + ty)`). A vertex's position in each of its bones is the inverse of that bone's
//! matrix applied to the slot matrix applied to the vertex, all mirrored to y-up.

use super::dragonbones::{Reader, fit};
use super::spine_mesh::settle;
use super::{ImportError, MAX_TRIANGLES, MAX_VERTICES, Obj, Read, length, number, whole};
use fixed::{Affine, Angle, Fx, Vec2Fx};
use game::Rgba;
use serde_json::value::RawValue;
use skel::{Attachment, Local, MeshVertices, SpriteRef};
use std::collections::BTreeMap;

const ONE: i64 = 65536;
/// The most bones one vertex may follow.
const MAX_INFLUENCES: usize = 4;

/// A local transform as a matrix: scale, shear, rotate, translate.
fn matrix(l: &Local) -> Affine {
    let turn = |degrees: Fx| Angle::from_degrees_fx(degrees);
    Affine::from_parts(
        Vec2Fx::new(l.x, l.y),
        turn(l.rotation),
        Vec2Fx::new(l.scale_x, l.scale_y),
        [turn(l.shear_x), turn(l.shear_y)],
    )
}

/// Keeps a vertex's four heaviest bones (ties to the lower index) and scales their weights back to a whole.
fn keep_heaviest(influences: &mut Vec<(u16, Vec2Fx, Fx)>) {
    influences.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
    influences.truncate(MAX_INFLUENCES);
    let sum: i64 = influences.iter().map(|(_, _, w)| i64::from(w.raw())).sum();
    if sum > 0 {
        for (_, _, w) in influences.iter_mut() {
            *w = Fx(i32::try_from(i64::from(w.raw()) * ONE / sum).unwrap_or(i32::MAX));
        }
    }
}

impl Reader<'_, '_, '_> {
    /// `[x0, y0, ...]` in y-down slot space as y-up points times the asset scale; `count` of them when given.
    fn points(&self, d: &Obj, count: Option<usize>) -> Read<Vec<Vec2Fx>> {
        let values = d.list("vertices")?;
        let what = format!("{} vertices", d.what);
        if values.len() / 2 > MAX_VERTICES {
            return Err(ImportError::one(format!(
                "{what}: more than {MAX_VERTICES}"
            )));
        }
        if !values.len().is_multiple_of(2)
            || count.is_some_and(|n| values.len() != n.saturating_mul(2))
        {
            let n = values.len();
            return Err(ImportError::one(format!(
                "{what}: {n} numbers for {count:?} vertices"
            )));
        }
        let len = |v: &RawValue| length(v, self.scale, ONE, &what);
        let point = |p: &[&RawValue]| {
            let y = fit(-i64::from(len(p[1])?), &what)?;
            Ok(Vec2Fx::new(Fx(len(p[0])?), Fx(y)))
        };
        values.chunks(2).map(point).collect()
    }

    /// The display's transform as a matrix in the slot bone's y-up space.
    pub(super) fn display_matrix(&self, d: &Obj) -> Read<(Affine, bool)> {
        let t = d.obj("transform", format!("{} transform", d.what))?;
        let local = self.local(t.as_ref())?;
        Ok((matrix(&local), local != Local::IDENTITY))
    }

    pub(super) fn polygon(&mut self, d: &Obj) -> Read<Attachment> {
        let (m, _) = self.display_matrix(d)?;
        let points = self
            .points(d, None)?
            .into_iter()
            .map(|p| m.apply(p))
            .collect();
        Ok(Attachment::BoundingBox {
            vertices: MeshVertices::Plain(points),
        })
    }

    pub(super) fn mesh(&mut self, d: &Obj) -> Read<Option<Attachment>> {
        let sprite = d.str("path")?.or(d.str("name")?).unwrap_or_default();
        let what = |part: &str| format!("{} {part}", d.what);
        let uv_values = d.list("uvs")?;
        if uv_values.len() / 2 > MAX_VERTICES {
            return Err(ImportError::one(what("uvs: more than the most vertices")));
        }
        if !uv_values.len().is_multiple_of(2) {
            return Err(ImportError::one(what("uvs: an odd count")));
        }
        let uv = |v: &RawValue| {
            let n = number(v, 65535, &what("uvs"))?;
            u16::try_from(n).map_err(|_| ImportError::one(what("uvs: outside 0 to 1")))
        };
        let uvs = uv_values
            .chunks(2)
            .map(|p| Ok([uv(p[0])?, uv(p[1])?]))
            .collect::<Read<Vec<_>>>()?;
        let indices: Vec<u16> = d.de("triangles")?.unwrap_or_default();
        if indices.len() / 3 > MAX_TRIANGLES {
            return Err(ImportError::one(what("triangles: more than the most")));
        }
        if !indices.len().is_multiple_of(3) || uvs.is_empty() || indices.is_empty() {
            return Err(ImportError::one(what("needs vertices and whole triangles")));
        }
        let points = self.points(d, Some(uvs.len()))?;
        let (display, transformed) = self.display_matrix(d)?;
        let vertices = if d.list("weights")?.is_empty() {
            MeshVertices::Plain(points.into_iter().map(|p| display.apply(p)).collect())
        } else if transformed
            && self
                .features
                .unsupported("transformed weighted meshes", &d.what)
        {
            return Ok(None);
        } else {
            MeshVertices::Weighted(self.weighted(d, &points)?)
        };
        Ok(Some(Attachment::Mesh {
            sprite: SpriteRef::unbound(&sprite),
            frame: 0,
            uvs,
            triangles: indices.chunks(3).map(|t| [t[0], t[1], t[2]]).collect(),
            vertices,
            hull: 0,
            color: Rgba::new(255, 255, 255, 255),
        }))
    }

    /// A Flash-order setup matrix, mirrored to y-up, its translation times the asset scale.
    fn pose(&self, m: &[&RawValue], what: &str) -> Read<Affine> {
        let n = |i: usize| number(m[i], ONE, what).map(Fx);
        let t = |i: usize| length(m[i], self.scale, ONE, what).map(Fx);
        let (a, b, c, d) = (n(0)?, n(1)?, n(2)?, n(3)?);
        let ty = fit(-i64::from(t(5)?.raw()), what)?;
        Ok(Affine {
            a,
            b: Fx(fit(-i64::from(c.raw()), what)?),
            c: Fx(fit(-i64::from(b.raw()), what)?),
            d,
            tx: t(4)?,
            ty: Fx(ty),
        })
    }

    fn weighted(&mut self, d: &Obj, points: &[Vec2Fx]) -> Read<Vec<Vec<(u16, Vec2Fx, Fx)>>> {
        let what = format!("{} weights", d.what);
        let slot_pose = d.list("slotPose")?;
        let slot = match slot_pose.len() {
            0 => Affine::IDENTITY,
            6 => self.pose(&slot_pose, &what)?,
            n => {
                return Err(ImportError::one(format!(
                    "{what}: slotPose has {n} numbers, not 6"
                )));
            }
        };
        let mut inverses = BTreeMap::new();
        let bone_pose = d.list("bonePose")?;
        if !bone_pose.len().is_multiple_of(7) {
            return Err(ImportError::one(format!(
                "{what}: bonePose is not groups of 7"
            )));
        }
        for group in bone_pose.chunks(7) {
            let bone = u16::try_from(whole(group[0], &what)?)
                .map_err(|_| ImportError::one(what.clone()))?;
            let inverse = self.pose(&group[1..], &what)?.inverse();
            inverses.insert(
                bone,
                inverse.ok_or_else(|| {
                    ImportError::one(format!("{what}: bone {bone}'s pose is singular"))
                })?,
            );
        }
        let values = d.list("weights")?;
        let (mut out, mut rest) = (Vec::with_capacity(points.len()), &values[..]);
        while let Some((n, tail)) = rest.split_first() {
            let p = points
                .get(out.len())
                .ok_or_else(|| ImportError::one(format!("{what}: more vertices than positions")))?;
            let n = usize::try_from(whole(n, &what)?).unwrap_or(0);
            let Some((group, tail)) = tail.split_at_checked(n.saturating_mul(2)).filter(|_| n > 0)
            else {
                return Err(ImportError::one(format!(
                    "{what}: vertex {} has {n} bones",
                    out.len()
                )));
            };
            let at = slot.apply(*p);
            let mut influences = Vec::with_capacity(n);
            for pair in group.chunks(2) {
                let bone = u16::try_from(whole(pair[0], &what)?)
                    .map_err(|_| ImportError::one(what.clone()))?;
                let inverse = inverses.get(&bone).ok_or_else(|| {
                    ImportError::one(format!("{what}: bone {bone} has no bonePose"))
                })?;
                let weight = number(pair[1], ONE, &what)?;
                if weight < 0 {
                    return Err(ImportError::one(format!("{what}: a negative weight")));
                }
                influences.push((bone, inverse.apply(at), Fx(weight)));
            }
            if n > MAX_INFLUENCES {
                self.features
                    .unsupported("vertices with more than four bones", &what);
                keep_heaviest(&mut influences);
            }
            settle(&mut influences);
            out.push(influences);
            rest = tail;
        }
        if out.len() != points.len() {
            return Err(ImportError::one(format!(
                "{what}: {} vertices, but {} positions",
                out.len(),
                points.len()
            )));
        }
        Ok(out)
    }
}
