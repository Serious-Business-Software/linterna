//! Camera-relative 3D frame interpolation.

use crate::blob3d::BlobShape3d;
use crate::debug_lines3d::{DebugLineVert3d, DebugLines3d};
use crate::particles3d::ParticleBatch3d;
use fixed::{Affine3, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::Color;
use game::d3::*;
use std::collections::HashMap;
use std::mem::{Discriminant, discriminant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawKind3d {
    Primitive(Primitive3d),
    Mesh {
        mesh: Mesh3dId,
        submesh: Option<u16>,
    },
    SkinnedMesh {
        mesh: Mesh3dId,
        group_mask: u64,
        palette_index: u32,
        morph_index: u32,
    },
    /// The mesh is in the item at `item_index`.
    GeneratedMesh,
    /// Which of [`Frame3d::skin_palettes`] moves it. The mesh is in the item at `item_index`.
    RiggedMesh(u32),
    /// Which of [`Frame3d::blobs`] it is. Colors and cells are in the item at `item_index`.
    Blob(u32),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instance3d {
    pub draw_id: u32,
    pub item_index: u32,
    pub kind: DrawKind3d,
    pub cam_rel_pos: [f32; 3],
    pub rot: [f32; 4],
    pub scale: [f32; 3],
    pub material: Material3d,
    pub cast_shadows: bool,
    pub cam_space_z: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BillboardInstance3d {
    pub draw_id: u32,
    pub item_index: u32,
    pub cam_rel_pos: [f32; 3],
    pub size: [f32; 2],
    pub cam_space_z: f32,
}
/// A cloud of splats, whose tint and shadow are in the item at `item_index`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplatInstance3d {
    pub draw_id: u32,
    pub item_index: u32,
    pub cloud: SplatCloud3dId,
    pub cam_rel_pos: [f32; 3],
    pub rot: [f32; 4],
    pub scale: [f32; 3],
    /// Which of [`Frame3d::skin_palettes`] moves its splats.
    pub palette: Option<u32>,
}
/// Ground that can be dug, which is in the item at `item_index`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldInstance3d {
    pub draw_id: u32,
    pub item_index: u32,
    /// The lowest corner of its first block. A field is never turned, scaled or moved.
    pub cam_rel_pos: [f32; 3],
    pub cast_shadows: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LightsUniform3d(pub Vec<(u32, [f32; 3])>);
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnvUniform3d(pub Environment3d);

pub type BoneMat3x4 = [[f32; 4]; 3];
#[derive(Clone, Debug, PartialEq)]
pub struct Frame3d {
    pub viewport_px: [u32; 4],
    pub camera_view_proj: [[f32; 4]; 4],
    pub camera_rot: [[f32; 4]; 4],
    pub opaque_draws: Vec<Instance3d>,
    pub transparent_draws: Vec<Instance3d>,
    pub billboards: Vec<BillboardInstance3d>,
    pub particles: Vec<ParticleBatch3d>,
    pub splats: Vec<SplatInstance3d>,
    pub fields: Vec<FieldInstance3d>,
    pub blobs: Vec<BlobShape3d>,
    pub debug_lines: DebugLines3d,
    /// The previews of digs, three corners to a triangle, counterclockwise from outside.
    pub field_previews: Vec<DebugLineVert3d>,
    pub terrains: Vec<(u32, u32, [f32; 3], bool)>,
    pub lights: LightsUniform3d,
    pub env: EnvUniform3d,
    /// Draws whose bones move from the same pose to the same pose have one palette.
    pub skin_palettes: Vec<Vec<BoneMat3x4>>,
    /// Whether any two draws have the same palette.
    pub shared_skin_palettes: bool,
    pub morph_batches: Vec<Vec<(u16, f32)>>,
    places: Places3d,
}

/// Where the items of a scene with shadows of lamps were and are, and how far between the two the frame is.
#[derive(Clone, Debug, Default, PartialEq)]
struct Places3d(Vec<Option<[WorldPos3; 2]>>, f32);

impl Frame3d {
    /// Where one item of the list is from another, when both are lights, grounds or things with a pose. While both keep
    /// still it is bit for bit the same in every frame, which places relative to the camera are not. In a scene without
    /// shadows of lamps there is none.
    pub fn place_from(&self, other: u32, item: u32) -> Option<[f32; 3]> {
        let Places3d(all, t) = &self.places;
        let of = |k: u32| all.get(k as usize).copied().flatten();
        let ([from, from_now], [to, to_now]) = (of(other)?, of(item)?);
        Some(rel_lerp(from, to, from_now, to_now, *t))
    }
}

pub(crate) fn fx_f(v: Fx) -> f32 {
    v.0 as f32 / 65536.0
}
pub(crate) fn vec_f(v: Vec3Fx) -> [f32; 3] {
    [fx_f(v.x), fx_f(v.y), fx_f(v.z)]
}
fn quat_f(q: QuatFx) -> [f32; 4] {
    q.components_q30().map(|c| c as f32 / 1_073_741_824.0)
}
pub(crate) fn rel_lerp(
    pe: WorldPos3,
    pp: WorldPos3,
    ce: WorldPos3,
    cp: WorldPos3,
    t: f32,
) -> [f32; 3] {
    let (pr, cr, td) = (pe.delta_raw(pp), ce.delta_raw(cp), f64::from(t));
    [0, 1, 2].map(|i| (((1.0 - td) * pr[i] as f64 + td * cr[i] as f64) / 65536.0) as f32)
}
fn slerp_f(a: [f32; 4], mut b: [f32; 4], t: f32) -> [f32; 4] {
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if dot < 0.0 {
        (b, dot) = ([-b[0], -b[1], -b[2], -b[3]], -dot);
    }
    let out = if dot > 0.9995 {
        [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * t)
    } else {
        let th = dot.clamp(-1.0, 1.0).acos();
        let (wa, wb) = (((1.0 - t) * th).sin() / th.sin(), (t * th).sin() / th.sin());
        [0, 1, 2, 3].map(|i| a[i] * wa + b[i] * wb)
    };
    let l = out.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-8);
    out.map(|v| v / l)
}
pub(crate) fn quat_mat([x, y, z, w]: [f32; 4]) -> [[f32; 4]; 4] {
    let (x2, y2, z2) = (x * 2.0, y * 2.0, z * 2.0);
    let [xx, yy, zz, xy, xz, yz, wx, wy, wz] = [
        x * x2,
        y * y2,
        z * z2,
        x * y2,
        x * z2,
        y * z2,
        w * x2,
        w * y2,
        w * z2,
    ];
    [
        [1.0 - yy - zz, xy + wz, xz - wy, 0.0],
        [xy - wz, 1.0 - xx - zz, yz + wx, 0.0],
        [xz + wy, yz - wx, 1.0 - xx - yy, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}
fn proj_mat(proj: Projection3d, aspect: f32) -> [[f32; 4]; 4] {
    use Projection3d::*;
    let (asp, mut m) = (aspect.max(1e-3), [[0.0f32; 4]; 4]);
    match proj {
        Perspective { fov_y, near, far } => {
            let fov = (fov_y.bits() as f64 / 4_294_967_296.0) * std::f64::consts::PI;
            let (f, n) = ((1.0 / fov.tan()) as f32, fx_f(near).max(1e-3));
            let d = n - fx_f(far).max(n + 1e-2);
            (m[0][0], m[1][1], m[2][2], m[2][3], m[3][2]) =
                (f / asp, f, (n - d) / d, -1.0, n * (n - d) / d);
        }
        Orthographic {
            half_height,
            near,
            far,
        } => {
            let (hh, n) = (fx_f(half_height).max(1e-3), fx_f(near));
            let d = n - fx_f(far).max(n + 1e-2);
            (m[0][0], m[1][1], m[2][2], m[3][2], m[3][3]) =
                (1.0 / (hh * asp), 1.0 / hh, 1.0 / d, n / d, 1.0);
        }
    }
    m
}
fn geom(it: &DrawItem3d) -> Option<(DrawKind3d, Pose3d, Vec3Fx, Material3d, bool)> {
    use DrawItem3d::{Mesh, Primitive};
    use DrawKind3d as K;
    let d = Material3d::pbr(Color::White);
    match *it {
        Primitive {
            pose: p,
            scale: s,
            shape: h,
            material: m,
            cast_shadows: c,
        } => Some((K::Primitive(h), p, s, m, c)),
        Mesh {
            pose: p,
            scale: s,
            mesh,
            submesh,
            material_override: o,
            cast_shadows: c,
        } => Some((K::Mesh { mesh, submesh }, p, s, o.unwrap_or(d), c)),
        DrawItem3d::GeneratedMesh {
            pose: p,
            scale: s,
            material: m,
            cast_shadows: c,
            ..
        } => Some((K::GeneratedMesh, p, s, m, c)),
        DrawItem3d::RiggedMesh {
            pose: p,
            scale: s,
            material: m,
            cast_shadows: c,
            ..
        } => Some((K::RiggedMesh(0), p, s, m, c)),
        DrawItem3d::Blob {
            pose: p,
            material: m,
            cast_shadows: c,
            ..
        } => Some((K::Blob(0), p, Vec3Fx::splat(Fx::ONE), m, c)),
        DrawItem3d::SkinnedMesh {
            pose: p,
            scale: s,
            mesh,
            group_mask,
            material_override: o,
            cast_shadows: c,
            ..
        } => Some((
            K::SkinnedMesh {
                mesh,
                group_mask,
                palette_index: 0,
                morph_index: 0,
            },
            p,
            s,
            o.unwrap_or(d),
            c,
        )),
        _ => None,
    }
}
fn splat_geom(it: &DrawItem3d) -> Option<(SplatCloud3dId, Pose3d, Vec3Fx)> {
    match *it {
        DrawItem3d::SplatCloud {
            pose, scale, cloud, ..
        }
        | DrawItem3d::LiveSplatCloud {
            pose, scale, cloud, ..
        } => Some((cloud, pose, scale)),
        _ => None,
    }
}
/// The bones that move a cloud, or none when it has no pose.
fn splat_bones(
    lists: [&DrawList3d; 2],
    before: Option<&DrawItem3d>,
    now: &DrawItem3d,
    t: f32,
) -> Option<Vec<BoneMat3x4>> {
    let bones = |list: usize, it: &DrawItem3d| match *it {
        DrawItem3d::LiveSplatCloud {
            cloud, skin_pose, ..
        } => Some((cloud, lists[list].skin_slice(skin_pose))),
        _ => None,
    };
    let (cloud, now) = bones(1, now).filter(|(_, now)| !now.is_empty())?;
    let before = before.and_then(|it| bones(0, it));
    Some(match before {
        Some((old, before)) if old == cloud && before.len() == now.len() => {
            lerp_bones(before, now, t)
        }
        _ => now.iter().copied().map(affine_rows).collect(),
    })
}
/// The bones of a camera's picture. Both slices tell a palette from another: two bodies can come to one pose from different
/// ones, and one of them can appear in it at once.
#[derive(Default)]
struct Palettes {
    shared: bool,
    indices: HashMap<(Option<DrawSlice3d>, DrawSlice3d), u32>,
    rows: Vec<Vec<BoneMat3x4>>,
}

impl Palettes {
    /// The palette for bones that go from `before`, if there is one that fits, to `now`.
    fn index(
        &mut self,
        [pl, cl]: [&DrawList3d; 2],
        before: Option<DrawSlice3d>,
        now: DrawSlice3d,
        t: f32,
    ) -> u32 {
        *self
            .indices
            .entry((before, now))
            .and_modify(|_| self.shared = true)
            .or_insert_with(|| {
                let current = cl.skin_slice(now);
                let previous = before.map(|s| pl.skin_slice(s));
                let rows = match previous {
                    Some(old) if old.len() == current.len() => lerp_bones(old, current, t),
                    _ => current.iter().copied().map(affine_rows).collect(),
                };
                let index = self.rows.len() as u32;
                self.rows.push(rows);
                index
            })
    }
}

fn lerp_bones(before: &[Affine3], now: &[Affine3], t: f32) -> Vec<BoneMat3x4> {
    if std::ptr::eq(before, now) {
        return now.iter().copied().map(affine_rows).collect();
    }
    let pairs = before.iter().zip(now);
    let between = |(&pa, &ca): (&Affine3, &Affine3)| {
        let (pr, cr) = (affine_rows(pa), affine_rows(ca));
        let mut out = pr;
        for r in 0..3 {
            for c in 0..4 {
                out[r][c] += (cr[r][c] - pr[r][c]) * t;
            }
        }
        out
    };
    pairs.map(between).collect()
}
fn affine_rows(a: Affine3) -> BoneMat3x4 {
    let [c0, c1, c2] = a.cols;
    let tr = a.translation;
    [
        [fx_f(c0.x), fx_f(c1.x), fx_f(c2.x), fx_f(tr.x)],
        [fx_f(c0.y), fx_f(c1.y), fx_f(c2.y), fx_f(tr.y)],
        [fx_f(c0.z), fx_f(c1.z), fx_f(c2.z), fx_f(tr.z)],
    ]
}
fn interp_skin(
    palettes: &mut Palettes,
    pl: &DrawList3d,
    cl: &DrawList3d,
    p_it: Option<&DrawItem3d>,
    c_it: &DrawItem3d,
    t: f32,
) -> (u32, Vec<(u16, f32)>) {
    let DrawItem3d::SkinnedMesh {
        mesh: cmesh,
        skin_pose: cs,
        morph_weights: cm,
        ..
    } = *c_it
    else {
        unreachable!("expected skinned mesh");
    };
    let c_mats = cl.skin_slice(cs);
    let prev_match = p_it.and_then(|it| match *it {
        DrawItem3d::SkinnedMesh {
            mesh: pmesh,
            skin_pose: ps,
            morph_weights: pm,
            ..
        } if pmesh == cmesh && pl.skin_slice(ps).len() == c_mats.len() => Some((ps, pm)),
        _ => None,
    });
    let pal = palettes.index([pl, cl], prev_match.map(|(ps, _)| ps), cs, t);
    let c_m = cl.morph_slice(cm);
    let mut morphs = Vec::new();
    if let Some((_, pm)) = prev_match {
        let p_m = pl.morph_slice(pm);
        for &(idx, cw) in c_m {
            let pw = p_m
                .iter()
                .find(|&&(i, _)| i == idx)
                .map_or(0.0, |&(_, w)| fx_f(w));
            morphs.push((idx, pw + (fx_f(cw) - pw) * t));
        }
        for &(idx, pw) in p_m {
            if !c_m.iter().any(|&(i, _)| i == idx) {
                morphs.push((idx, fx_f(pw) * (1.0 - t)));
            }
        }
    } else {
        for &(idx, cw) in c_m {
            morphs.push((idx, fx_f(cw)));
        }
    }
    (pal, morphs)
}
/// Whether a blob split or merged since the last tick. Its middle jumps with its parts, so neither is blended.
fn other_parts(before: &DrawItem3d, now: &DrawItem3d) -> bool {
    match (before, now) {
        (DrawItem3d::Blob { blob: a, .. }, DrawItem3d::Blob { blob: b, .. }) => {
            a.parts().len() != b.parts().len()
        }
        _ => false,
    }
}
fn lpos(it: &DrawItem3d) -> Option<WorldPos3> {
    match *it {
        DrawItem3d::Light {
            kind: Light3dKind::Point { pos, .. } | Light3dKind::Spot { pos, .. },
            ..
        } => Some(pos),
        _ => None,
    }
}
fn ter_orig(it: &DrawItem3d) -> Option<(WorldPos3, bool)> {
    match *it {
        DrawItem3d::TileExtrusion {
            ref spec,
            cast_shadows,
        } => Some((spec.origin, cast_shadows)),
        DrawItem3d::HeightField {
            ref spec,
            cast_shadows,
        } => Some((spec.origin, cast_shadows)),
        _ => None,
    }
}
fn build_one(
    [pl, cl]: [&DrawList3d; 2],
    [pc, cc]: [Camera3d; 2],
    vp: [u32; 4],
    (t, asp): (f32, f32),
) -> Frame3d {
    let (t, pe, ce) = (t.clamp(0.0, 1.0), pc.eye, cc.eye);
    let cam_q = slerp_f(quat_f(pc.orientation), quat_f(cc.orientation), t);
    let view = quat_mat([-cam_q[0], -cam_q[1], -cam_q[2], cam_q[3]]);
    let proj = proj_mat(cc.projection, asp);
    let camera_view_proj =
        [0, 1, 2, 3].map(|c| [0, 1, 2, 3].map(|r| (0..4).map(|k| proj[k][r] * view[c][k]).sum()));
    let cz = |p: [f32; 3]| view[0][2] * p[0] + view[1][2] * p[1] + view[2][2] * p[2];
    // Two lists whose numbers only grow are walked side by side. In any other, the first item of the same kind with the
    // same number is the one before, also when the picture stands still.
    let ordered = |list: &DrawList3d| list.items().windows(2).all(|pair| pair[0].0 < pair[1].0);
    let merge = ordered(pl) && (std::ptr::eq(pl, cl) || ordered(cl));
    let mut cursor = 0;
    let mut pmap: HashMap<(u32, Discriminant<DrawItem3d>), usize> = HashMap::new();
    if !merge {
        pmap.reserve(pl.items().len());
        for (i, (id, _, it)) in pl.items().iter().enumerate() {
            pmap.entry((*id, discriminant(it))).or_insert(i);
        }
    }
    let (
        mut opaque_draws,
        mut transparent_draws,
        mut billboards,
        mut terrains,
        mut lights,
        mut palettes,
        mut morph_batches,
    ) = (
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Palettes::default(),
        Vec::new(),
    );
    let (mut particles, mut splats, mut fields) = (Vec::new(), Vec::new(), Vec::new());
    let mut blobs = Vec::new();
    let mut places = vec![None; cl.lamp_shadows().map_or(0, |_| cl.items().len())];
    for (idx, (id, snap, item)) in cl.items().iter().enumerate() {
        let item_index = idx as u32;
        // Clouds need the index again when generating instances.
        let prev_index = if *snap {
            None
        } else if !merge {
            pmap.get(&(*id, discriminant(item))).copied()
        } else if std::ptr::eq(pl, cl) {
            Some(idx)
        } else {
            while pl.items().get(cursor).is_some_and(|v| v.0 < *id) {
                cursor += 1;
            }
            pl.items()
                .get(cursor)
                .filter(|v| v.0 == *id && discriminant(&v.2) == discriminant(item))
                .map(|_| cursor)
        };
        let p_it = prev_index.map(|i| &pl.items()[i].2);
        let p_it = p_it.filter(|before| !other_parts(before, item));
        if let Some((mut kind, pose, sc, material, cast_shadows)) = geom(item) {
            if let DrawKind3d::SkinnedMesh {
                ref mut palette_index,
                ref mut morph_index,
                ..
            } = kind
            {
                let (pal, morphs) = interp_skin(&mut palettes, pl, cl, p_it, item, t);
                *palette_index = pal;
                *morph_index = morph_batches.len() as u32;
                morph_batches.push(morphs);
            }
            if let (DrawKind3d::RiggedMesh(index), DrawItem3d::RiggedMesh { skin_pose, .. }) =
                (&mut kind, item)
            {
                // Another mesh since the last tick is another body on the same skeleton, so its motion goes on.
                let before = match p_it {
                    Some(DrawItem3d::RiggedMesh { skin_pose, .. }) => Some(*skin_pose),
                    _ => None,
                };
                *index = palettes.index([pl, cl], before, *skin_pose, t);
            }
            if let (DrawKind3d::Blob(index), DrawItem3d::Blob { blob, .. }) = (&mut kind, item) {
                *index = blobs.len() as u32;
                blobs.push(match p_it {
                    Some(DrawItem3d::Blob { blob: before, .. }) => {
                        BlobShape3d::between(before, blob, t)
                    }
                    _ => BlobShape3d::new(blob),
                });
            }
            let (pp, pr, ps) = p_it.and_then(geom).map_or(
                (pose.pos, quat_f(pose.rot), vec_f(sc)),
                |(_, p, s, _, _)| (p.pos, quat_f(p.rot), vec_f(s)),
            );
            let cam_rel_pos = rel_lerp(pe, pp, ce, pose.pos, t);
            places.get_mut(idx).map(|p| p.insert([pp, pose.pos]));
            let (rot, cs) = (slerp_f(pr, quat_f(pose.rot), t), vec_f(sc));
            let scale = [0, 1, 2].map(|k| ps[k] + (cs[k] - ps[k]) * t);
            let dst = if material.alpha_mode == AlphaMode3d::Blend {
                &mut transparent_draws
            } else {
                &mut opaque_draws
            };
            dst.push(Instance3d {
                draw_id: *id,
                item_index,
                kind,
                cam_rel_pos,
                rot,
                scale,
                material,
                cast_shadows,
                cam_space_z: cz(cam_rel_pos),
            });
        } else if let DrawItem3d::Billboard { pos, size, .. } = *item {
            let cs = [fx_f(size.x), fx_f(size.y)];
            let (pp, ps) = p_it.map_or((pos, cs), |it| match *it {
                DrawItem3d::Billboard {
                    pos: p, size: s, ..
                } => (p, [fx_f(s.x), fx_f(s.y)]),
                _ => (pos, cs),
            });
            let cam_rel_pos = rel_lerp(pe, pp, ce, pos, t);
            let size = [0, 1].map(|k| ps[k] + (cs[k] - ps[k]) * t);
            billboards.push(BillboardInstance3d {
                draw_id: *id,
                item_index,
                cam_rel_pos,
                size,
                cam_space_z: cz(cam_rel_pos),
            });
        } else if let Some((orig, cs)) = ter_orig(item) {
            places.get_mut(idx).map(|p| p.insert([orig; 2]));
            terrains.push((*id, item_index, rel_lerp(pe, orig, ce, orig, t), cs));
        } else if let DrawItem3d::Field {
            field,
            cast_shadows,
            ..
        } = item
        {
            let corner = WorldPos3::ORIGIN.offset(field.block_corner([0; 3]));
            fields.push(FieldInstance3d {
                draw_id: *id,
                item_index,
                cam_rel_pos: rel_lerp(pe, corner, ce, corner, t),
                cast_shadows: *cast_shadows,
            });
        } else if let Some(cp) = lpos(item) {
            let pp = p_it.and_then(lpos).unwrap_or(cp);
            places.get_mut(idx).map(|p| p.insert([pp, cp]));
            lights.push((item_index, rel_lerp(pe, pp, ce, cp, t)));
        } else if let Some((cloud, pose, sc)) = splat_geom(item) {
            let (_, old, os) = p_it.and_then(splat_geom).unwrap_or((cloud, pose, sc));
            let (ps, cs) = (vec_f(os), vec_f(sc));
            let palette = splat_bones([pl, cl], p_it, item, t).map(|bones| {
                palettes.rows.push(bones);
                palettes.rows.len() as u32 - 1
            });
            splats.push(SplatInstance3d {
                draw_id: *id,
                item_index,
                cloud,
                cam_rel_pos: rel_lerp(pe, old.pos, ce, pose.pos, t),
                rot: slerp_f(quat_f(old.rot), quat_f(pose.rot), t),
                scale: [0, 1, 2].map(|k| ps[k] + (cs[k] - ps[k]) * t),
                palette,
            });
        } else {
            particles.extend(ParticleBatch3d::new(
                [pl, cl],
                [pe, ce],
                idx,
                prev_index,
                t,
                cz,
            ));
        }
    }
    transparent_draws.sort_by(|a, b| a.cam_space_z.total_cmp(&b.cam_space_z));
    billboards.sort_by(|a, b| a.cam_space_z.total_cmp(&b.cam_space_z));
    Frame3d {
        viewport_px: vp,
        camera_view_proj,
        camera_rot: quat_mat(cam_q),
        opaque_draws,
        transparent_draws,
        billboards,
        particles,
        splats,
        fields,
        blobs,
        debug_lines: DebugLines3d::new([pl, cl], [pe, ce], t),
        field_previews: crate::field_previews::corners(cl, [pe, ce], t),
        terrains,
        lights: LightsUniform3d(lights),
        env: EnvUniform3d(cl.environment()),
        skin_palettes: palettes.rows,
        shared_skin_palettes: palettes.shared,
        morph_batches,
        places: Places3d(places, t),
    }
}

pub fn build_frame_3d(p: &DrawList3d, c: &DrawList3d, alpha: f32, asp: f32) -> Option<Frame3d> {
    let cc = *c.cameras().first()?;
    let pc = p.cameras().first().copied().unwrap_or(cc);
    Some(build_one([p, c], [pc, cc], [0, 0, 1, 1], (alpha, asp)))
}
pub fn build_frames_3d(p: &DrawList3d, c: &DrawList3d, alpha: f32, sz: [u32; 2]) -> Vec<Frame3d> {
    if sz[0] == 0 || sz[1] == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, cc) in c.cameras().iter().enumerate() {
        if let Some(vp) = cc.viewport.pixels(sz) {
            let pc = p.cameras().get(i).copied().unwrap_or(*cc);
            let a = vp[2] as f32 / vp[3] as f32;
            out.push(build_one([p, c], [pc, *cc], vp, (alpha, a)));
        }
    }
    out
}
