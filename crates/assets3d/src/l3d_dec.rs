use crate::animation::{
    JointAsset3d, RawClipAsset3d, RawEvent3d, RawInterp3d, RawTangentData3d, RawTangents3d,
    RawTrack3d, RawTrackKind3d, SkinBindAsset3d, check_joint_count,
};
use crate::extract::{ColliderTag3d, EquipmentSet3d, ExtractedCollider3d, ModelSimData, Socket3d};
use crate::forward::AuthoredForward;
use crate::material::{DecodedTexture3d, MaterialAsset3d, UvTransform3d};
use crate::model::ModelAsset3d;
use crate::morph::MorphTargetAsset3d;
use crate::verts::{L3D_MAGIC, L3dVertexWords, SubmeshAsset3d};
use crate::wire::Asset3dError;
use fixed::{Aabb3, Affine3, Fx, QuatFx, Vec2Fx, Vec3Fx};
use game::Rgba;
use game::d3::AlphaMode3d;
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
    pub fn u64(&mut self) -> Result<u64, Asset3dError> {
        Ok(u64::from_le_bytes(self.arr()?))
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
    pub fn aff(&mut self) -> Result<Affine3, Asset3dError> {
        let cols = [self.vec3()?, self.vec3()?, self.vec3()?];
        Ok(Affine3 {
            cols,
            translation: self.vec3()?,
        })
    }
    pub fn flag(&mut self) -> Result<bool, Asset3dError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Asset3dError::InvalidL3d("bool")),
        }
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

fn dec_w3(d: &mut Dec<'_>) -> Result<Vec<[u32; 3]>, Asset3dError> {
    d.vec(12, |d| Ok([d.u32()?, d.u32()?, d.u32()?]))
}

fn dec_td(d: &mut Dec<'_>) -> Result<RawTangentData3d, Asset3dError> {
    match d.u8()? {
        0 => Ok(RawTangentData3d::Vec3(d.vec(12, Dec::vec3)?)),
        1 => {
            Ok(RawTangentData3d::Quat4(d.vec(16, |d| {
                Ok([d.i32()?, d.i32()?, d.i32()?, d.i32()?])
            })?))
        }
        2 => Ok(RawTangentData3d::Weights(d.vec(4, Dec::fx)?)),
        _ => Err(Asset3dError::InvalidL3d("tangent")),
    }
}

fn dec_submesh(d: &mut Dec<'_>) -> Result<SubmeshAsset3d, Asset3dError> {
    let name = d.str()?;
    let part_order = d.opt(Dec::u32)?;
    let group = d.u8()?;
    let material = d.opt(Dec::u16)?;
    let skin = d.opt(Dec::u16)?;
    let bone_palette = d.vec(2, Dec::u16)?;
    let vc = d.u32()? as usize;
    let vsz = std::mem::size_of::<L3dVertexWords>();
    let vb = d.take(
        vc.checked_mul(vsz)
            .ok_or(Asset3dError::InvalidL3d("count"))?,
    )?;
    let vertices = vb
        .chunks_exact(vsz)
        .map(bytemuck::pod_read_unaligned)
        .collect();
    let indices = d.vec(4, Dec::u32)?;
    let morph_targets = d.vec(16, |d| {
        Ok(MorphTargetAsset3d {
            name: d.str()?,
            pos_deltas: dec_w3(d)?,
            normal_deltas: dec_w3(d)?,
            tangent_deltas: dec_w3(d)?,
        })
    })?;
    let default_morph_weights = d.vec(4, Dec::fx)?;
    Ok(SubmeshAsset3d {
        name,
        part_order,
        group,
        material,
        skin,
        bone_palette,
        vertices,
        indices,
        morph_targets,
        default_morph_weights,
    })
}

pub(crate) fn dec_mat(d: &mut Dec<'_>) -> Result<MaterialAsset3d, Asset3dError> {
    let b = d.arr::<10>()?;
    let emissive_strength = d.fx()?;
    let alpha_mode = match d.u8()? {
        0 => AlphaMode3d::Opaque,
        1 => AlphaMode3d::Mask { cutoff: d.u8()? },
        2 => AlphaMode3d::Blend,
        _ => return Err(Asset3dError::InvalidL3d("alpha")),
    };
    let double_sided = d.flag()?;
    let unlit = d.flag()?;
    let uv_transform = UvTransform3d {
        offset: Vec2Fx::new(d.fx()?, d.fx()?),
        scale: Vec2Fx::new(d.fx()?, d.fx()?),
        rotation: d.fx()?,
        tex_coord: d.u32()?,
    };
    Ok(MaterialAsset3d {
        base_color: Rgba::new(b[0], b[1], b[2], b[3]),
        metallic: b[4],
        roughness: b[5],
        emissive: Rgba::new(b[6], b[7], b[8], b[9]),
        emissive_strength,
        alpha_mode,
        double_sided,
        unlit,
        uv_transform,
        base_color_tex: d.opt(Dec::u32)?,
        normal_tex: d.opt(Dec::u32)?,
        metallic_roughness_tex: d.opt(Dec::u32)?,
        occlusion_tex: d.opt(Dec::u32)?,
        emissive_tex: d.opt(Dec::u32)?,
    })
}

pub(crate) fn dec_skin(d: &mut Dec<'_>) -> Result<SkinBindAsset3d, Asset3dError> {
    let name = d.str()?;
    let root_transform = d.aff()?;
    // Looks at the count, which `vec` reads again.
    check_joint_count(Dec(d.0).u32()? as usize)?;
    let joints = d.vec(93, |d| {
        Ok(JointAsset3d {
            name: d.str()?,
            parent: d.opt(Dec::u16)?,
            rest_pos: d.vec3()?,
            rest_rot: d.quat()?,
            rest_scale: d.vec3()?,
            inverse_bind: d.aff()?,
        })
    })?;
    Ok(SkinBindAsset3d {
        name,
        joints,
        root_transform,
    })
}

pub(crate) fn dec_clip(d: &mut Dec<'_>, sim0: bool) -> Result<RawClipAsset3d, Asset3dError> {
    let name = d.str()?;
    let duration_us = d.u64()?;
    let tracks = d.vec(if sim0 { 14 } else { 13 }, |d| {
        let joint = d.u16()?;
        let interp = match d.u8()? {
            0 => RawInterp3d::Step,
            1 => RawInterp3d::Linear,
            2 => RawInterp3d::CubicSpline,
            _ => return Err(Asset3dError::InvalidL3d("interp")),
        };
        let times_us = if sim0 {
            crate::l3d2_sim::dec_times(d)?
        } else {
            d.vec(8, Dec::u64)?
        };
        let values = match d.u8()? {
            0 => RawTrackKind3d::Translation(d.vec(12, Dec::vec3)?),
            1 => RawTrackKind3d::Rotation(if sim0 {
                d.vec(8, |d| crate::l3d2_sim::unpack_quat_s3(d.arr()?))?
            } else {
                d.vec(16, Dec::quat)?
            }),
            2 => RawTrackKind3d::Scale(d.vec(12, Dec::vec3)?),
            3 => RawTrackKind3d::Weights {
                targets: d.u16()?,
                values: d.vec(4, Dec::fx)?,
            },
            _ => return Err(Asset3dError::InvalidL3d("track")),
        };
        let tangents = d.opt(|d| {
            Ok(RawTangents3d {
                in_tangent: dec_td(d)?,
                out_tangent: dec_td(d)?,
            })
        })?;
        Ok(RawTrack3d {
            joint,
            interp,
            times_us,
            values,
            tangents,
        })
    })?;
    let events = d.vec(12, |d| {
        Ok(RawEvent3d {
            time_us: d.u64()?,
            name: d.str()?,
        })
    })?;
    Ok(RawClipAsset3d {
        name,
        duration_us,
        tracks,
        events,
    })
}

impl ModelAsset3d {
    pub fn decode_l3d_sim(bytes: &[u8]) -> Result<([u8; 32], ModelSimData), Asset3dError> {
        if bytes.len() >= 4 && bytes[..4] == crate::l3d2_types::L3D2_MAGIC {
            let bundle = crate::l3d2_sim::L3dSimBundle::decode(bytes)?;
            return Ok((bundle.sim_fingerprint, bundle.sim));
        }
        let (mut d, fingerprint) = verify_l3d_body(bytes)?;
        let sim = dec_sim(&mut d)?;
        Ok((fingerprint, sim))
    }

    /// Reads a packed model whole: what it simulates with, every vertex and triangle at full detail, and its textures.
    /// For a rig, colliders or sockets alone, [`crate::L3dSimBundle::decode`] is far cheaper.
    ///
    /// Newer packs (`L3D2`) round what they store, so normals, morph targets and compressed textures come back close to
    /// the source and not exact. A model may have one more texture than its source for each image that was used both as
    /// colour and as data.
    pub fn decode_l3d(bytes: &[u8]) -> Result<Self, Asset3dError> {
        if bytes.len() >= 4 && bytes[..4] == crate::l3d2_types::L3D2_MAGIC {
            return crate::l3d2_decode::decode_l3d2_model(bytes);
        }
        let (mut d, fingerprint) = verify_l3d_body(bytes)?;
        let sim = dec_sim(&mut d)?;
        let submeshes = d.vec(28, dec_submesh)?;
        let materials = d.vec(46, dec_mat)?;
        let textures = d.vec(12, |d| {
            Ok(DecodedTexture3d {
                width: d.u32()?,
                height: d.u32()?,
                rgba: d.bytes()?,
            })
        })?;
        let skins = d.vec(56, dec_skin)?;
        let clips = d.vec(20, |d| dec_clip(d, false))?;
        if !d.0.is_empty() {
            return Err(Asset3dError::InvalidL3d("trailing"));
        }
        Ok(Self {
            fingerprint,
            sim,
            submeshes,
            materials,
            textures,
            skins,
            clips,
        })
    }
}
