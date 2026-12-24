use crate::extract::{ColliderTag3d, EquipmentSet3d, ExtractedCollider3d, ModelSimData, Socket3d};
use crate::forward::AuthoredForward;
use crate::model::ModelAsset3d;
use crate::verts::L3D_MAGIC;
use crate::wire::Asset3dError;
use fixed::{Aabb3, Fx, QuatFx, Vec3Fx};
use sha2::{Digest, Sha256};

pub(crate) struct Dec<'a>(pub &'a [u8]);

impl<'a> Dec<'a> {
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], Asset3dError> {
        if self.0.len() < n {
            return Err(Asset3dError::InvalidL3d("eof"));
        }
        let (head, tail) = self.0.split_at(n);
        self.0 = tail;
        Ok(head)
    }
    pub fn arr<const N: usize>(&mut self) -> Result<[u8; N], Asset3dError> {
        let s = self.take(N)?;
        let mut out = [0u8; N];
        out.copy_from_slice(s);
        Ok(out)
    }
    pub fn u8(&mut self) -> Result<u8, Asset3dError> {
        Ok(self.arr::<1>()?[0])
    }
    pub fn u16(&mut self) -> Result<u16, Asset3dError> {
        Ok(u16::from_le_bytes(self.arr()?))
    }
    pub fn u32(&mut self) -> Result<u32, Asset3dError> {
        Ok(u32::from_le_bytes(self.arr()?))
    }
    pub fn i32(&mut self) -> Result<i32, Asset3dError> {
        Ok(i32::from_le_bytes(self.arr()?))
    }
    pub fn fx(&mut self) -> Result<Fx, Asset3dError> {
        Ok(Fx(self.i32()?))
    }
    pub fn vec3(&mut self) -> Result<Vec3Fx, Asset3dError> {
        Ok(Vec3Fx::new(self.fx()?, self.fx()?, self.fx()?))
    }
    pub fn quat(&mut self) -> Result<QuatFx, Asset3dError> {
        let c = [self.i32()?, self.i32()?, self.i32()?, self.i32()?];
        QuatFx::from_q30_exact(c).ok_or(Asset3dError::InvalidL3d("quat"))
    }
    pub fn bytes(&mut self) -> Result<Vec<u8>, Asset3dError> {
        let n = self.u32()? as usize;
        Ok(self.take(n)?.to_vec())
    }
    pub fn str(&mut self) -> Result<String, Asset3dError> {
        let b = self.bytes()?;
        String::from_utf8(b).map_err(|_| Asset3dError::InvalidL3d("utf8"))
    }
    pub fn opt<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<T, Asset3dError>,
    ) -> Result<Option<T>, Asset3dError> {
        match self.u8()? {
            0 => Ok(None),
            1 => Ok(Some(f(self)?)),
            _ => Err(Asset3dError::InvalidL3d("opt")),
        }
    }
    pub fn vec<T>(
        &mut self,
        min_bytes: usize,
        mut f: impl FnMut(&mut Self) -> Result<T, Asset3dError>,
    ) -> Result<Vec<T>, Asset3dError> {
        let n = self.u32()? as usize;
        let need = n
            .checked_mul(min_bytes)
            .ok_or(Asset3dError::InvalidL3d("count"))?;
        if need > self.0.len() {
            return Err(Asset3dError::InvalidL3d("count"));
        }
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            out.push(f(self)?);
        }
        Ok(out)
    }
}

pub(crate) fn verify_l3d_body(bytes: &[u8]) -> Result<(Dec<'_>, [u8; 32]), Asset3dError> {
    if bytes.len() < 72 {
        return Err(Asset3dError::InvalidL3d("truncated"));
    }
    let (body, tag) = bytes.split_at(bytes.len() - 32);
    if body[..4] != L3D_MAGIC {
        return Err(Asset3dError::InvalidL3d("magic"));
    }
    let digest: [u8; 32] = Sha256::digest(body).into();
    if digest.as_slice() != tag {
        return Err(Asset3dError::InvalidL3d("checksum"));
    }
    let mut d = Dec(&body[4..]);
    if d.u32()? != 1 {
        return Err(Asset3dError::InvalidL3d("version"));
    }
    let fingerprint = d.arr::<32>()?;
    Ok((d, fingerprint))
}

pub(crate) fn dec_sim(d: &mut Dec<'_>) -> Result<ModelSimData, Asset3dError> {
    let authored_forward = match d.u8()? {
        0 => AuthoredForward::PosZ,
        1 => AuthoredForward::NegZ,
        2 => AuthoredForward::PosX,
        3 => AuthoredForward::NegX,
        _ => return Err(Asset3dError::InvalidL3d("forward")),
    };
    let bounds = Aabb3 {
        min: d.vec3()?,
        max: d.vec3()?,
    };
    let sockets = d.vec(33, |d| {
        Ok(Socket3d {
            name: d.str()?,
            bone: d.opt(Dec::u16)?,
            local_pos: d.vec3()?,
            local_rot: d.quat()?,
        })
    })?;
    let equipment_sets = d.vec(9, |d| {
        Ok(EquipmentSet3d {
            id: d.str()?,
            parts: d.vec(4, Dec::str)?,
            group: d.u8()?,
        })
    })?;
    let submesh_groups = d.bytes()?;
    let colliders = d.vec(33, |d| {
        let name = d.str()?;
        let kind = match d.u8()? {
            0 => ColliderTag3d::Convex,
            1 => ColliderTag3d::TriMesh,
            2 => ColliderTag3d::Trigger,
            _ => return Err(Asset3dError::InvalidL3d("collider")),
        };
        Ok(ExtractedCollider3d {
            name,
            kind,
            aabb: Aabb3 {
                min: d.vec3()?,
                max: d.vec3()?,
            },
            hull_points: d.vec(12, Dec::vec3)?,
        })
    })?;
    Ok(ModelSimData {
        authored_forward,
        bounds,
        sockets,
        equipment_sets,
        submesh_groups,
        colliders,
    })
}

impl ModelAsset3d {
    pub fn decode_l3d_sim(bytes: &[u8]) -> Result<([u8; 32], ModelSimData), Asset3dError> {
        let (mut d, fingerprint) = verify_l3d_body(bytes)?;
        let sim = dec_sim(&mut d)?;
        Ok((fingerprint, sim))
    }
}
