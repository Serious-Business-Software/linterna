//! Spine meshes and weighted vertices (rules 3 and 31). A mesh's `vertices` list holds two numbers per vertex when
//! it is unweighted; otherwise, per vertex, a bone count and then a bone index, a position in that bone's space and
//! a weight per bone. Each weight is rounded to the nearest raw unit and the residue (`Fx::ONE` minus their sum)
//! goes to the largest weight, ties to the lowest bone index, so every vertex's weights sum to exactly one.

use super::spine::{ONE, Reader};
use super::{ImportError, MAX_TRIANGLES, MAX_VERTICES, Obj, Read, length, number, whole};
use fixed::{Fx, Vec2Fx};
use serde_json::value::RawValue;
use skel::{Attachment, MeshVertices, SpriteRef};

/// The most bones one vertex may follow.
const MAX_INFLUENCES: usize = 4;

/// Adds the residue of `weights` (raw units) to the largest, ties to the lowest bone index.
pub(super) fn settle(influences: &mut [(u16, Vec2Fx, Fx)]) {
    let sum: i64 = influences.iter().map(|(_, _, w)| i64::from(w.raw())).sum();
    let largest = (0..influences.len()).max_by(|&i, &j| {
        let (a, b) = (&influences[i], &influences[j]);
        a.2.cmp(&b.2).then(b.0.cmp(&a.0))
    });
    if let Some(i) = largest {
        let w = i64::from(influences[i].2.raw()) + i64::from(Fx::ONE.raw()) - sum;
        influences[i].2 = Fx(i32::try_from(w).unwrap_or(i32::MAX));
    }
}

impl Reader<'_, '_, '_> {
    pub(super) fn mesh(&mut self, a: &Obj, key: &str) -> Read<Attachment> {
        let sprite = a
            .str("path")?
            .or(a.str("name")?)
            .unwrap_or_else(|| key.to_string());
        let what = |part: &str| format!("{} {part}", a.what);
        let uv_values = a.list("uvs")?;
        if !uv_values.len().is_multiple_of(2) {
            return Err(ImportError::one(what("uvs: an odd count")));
        }
        if uv_values.len() / 2 > MAX_VERTICES {
            return Err(ImportError::one(what("uvs: more than the most vertices")));
        }
        let mut uvs = Vec::with_capacity(uv_values.len() / 2);
        for pair in uv_values.chunks(2) {
            let uv = |v: &RawValue| {
                let n = number(v, 65535, &what("uvs"))?;
                u16::try_from(n).map_err(|_| ImportError::one(what("uvs: outside 0 to 1")))
            };
            uvs.push([uv(pair[0])?, uv(pair[1])?]);
        }
        let indices: Vec<u16> = a.de("triangles")?.unwrap_or_default();
        if indices.len() / 3 > MAX_TRIANGLES {
            return Err(ImportError::one(what("triangles: more than the most")));
        }
        if !indices.len().is_multiple_of(3) {
            return Err(ImportError::one(what("triangles: not a multiple of three")));
        }
        if uvs.is_empty() || indices.is_empty() {
            return Err(ImportError::one(what("has no vertices or no triangles")));
        }
        let triangles = indices.chunks(3).map(|t| [t[0], t[1], t[2]]).collect();
        let vertices = self.vertices(a, uvs.len())?;
        let hull = u16::try_from(a.int("hull", 0)?).map_err(|_| ImportError::one(what("hull")))?;
        let color = self.color(a, "color")?;
        let sprite = SpriteRef::unbound(&sprite);
        Ok(Attachment::Mesh {
            sprite,
            frame: 0,
            uvs,
            triangles,
            vertices,
            hull,
            color,
        })
    }

    /// `count` vertices of a mesh or bounding box, plain or weighted.
    pub(super) fn vertices(&self, a: &Obj, count: usize) -> Read<MeshVertices> {
        let values = a.list("vertices")?;
        let what = format!("{} vertices", a.what);
        let len = |v: &RawValue| length(v, self.scale, ONE, &what).map(Fx);
        if values.len() == count.saturating_mul(2) {
            let points = values
                .chunks(2)
                .map(|p| Ok(Vec2Fx::new(len(p[0])?, len(p[1])?)));
            return Ok(MeshVertices::Plain(points.collect::<Read<_>>()?));
        }
        let mut out = Vec::new();
        let mut rest = &values[..];
        while let Some((n, tail)) = rest.split_first() {
            let n = usize::try_from(whole(n, &what)?).unwrap_or(0);
            if n == 0 || n > MAX_INFLUENCES {
                let k = out.len();
                return Err(ImportError::one(format!(
                    "{what}: vertex {k} has {n} bones; 1 to 4 are read"
                )));
            }
            let Some((group, tail)) = tail.split_at_checked(n * 4) else {
                return Err(ImportError::one(format!("{what}: ends inside a vertex")));
            };
            let mut influences = Vec::with_capacity(n);
            for b in group.chunks(4) {
                let bone = u16::try_from(whole(b[0], &what)?)
                    .map_err(|_| ImportError::one(what.clone()))?;
                let at = Vec2Fx::new(len(b[1])?, len(b[2])?);
                influences.push((bone, at, Fx(number(b[3], ONE, &what)?)));
            }
            settle(&mut influences);
            out.push(influences);
            rest = tail;
        }
        if out.len() != count {
            let n = out.len();
            return Err(ImportError::one(format!(
                "{what}: {n} vertices, but {count} expected"
            )));
        }
        Ok(MeshVertices::Weighted(out))
    }
}
