//! Camera-relative 3D frame interpolation.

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
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplatInstance3d {
    pub draw_id: u32,
    pub item_index: u32,
    pub cloud: SplatCloudId,
    pub cam_rel_pos: [f32; 3],
    pub rot: [f32; 4],
    pub scale: [f32; 3],
    pub palette_index: Option<u32>,
    pub tint: Color,
    pub scale_mul: f32,
    pub softness_mul: f32,
    pub mode: SplatRenderMode,
    pub cast_shadows: bool,
    pub cam_space_z: f32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClusterMeshSource {
    Static(ClusterMeshId),
    Dynamic(DynamicClusterBlob),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClusterInstance3d {
    pub draw_id: u32,
    pub item_index: u32,
    pub mesh: ClusterMeshSource,
    pub cam_rel_pos: [f32; 3],
    pub rot: [f32; 4],
    pub scale: [f32; 3],
    pub prev_cam_rel_pos: [f32; 3],
    pub prev_rot: [f32; 4],
    pub prev_scale: [f32; 3],
    pub palette_index: Option<u32>,
    pub tint: Color,
    pub pixel_error_target: f32,
    pub mode: ClusterRenderMode,
    pub cast_shadows: bool,
    pub cam_space_z: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebugLineVert3d {
    pub pos: [f32; 3],
    pub rgba: [f32; 4],
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LightsUniform3d(pub Vec<(u32, [f32; 3])>);
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnvUniform3d(pub Environment3d);

pub type BoneMat3x4 = [[f32; 4]; 3];

#[derive(Clone, Debug, PartialEq)]
pub struct SdfFrame3d {
    pub eye_world: [f32; 3],
    pub near_far: [f32; 2],
    pub scene: SdfScene3d,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame3d {
    pub viewport_px: [u32; 4],
    pub camera_view_proj: [[f32; 4]; 4],
    pub prev_camera_view_proj: [[f32; 4]; 4],
    pub camera_rot: [[f32; 4]; 4],
    pub camera_eye_mod: [f32; 3],
    pub opaque_draws: Vec<Instance3d>,
    pub transparent_draws: Vec<Instance3d>,
    pub billboards: Vec<BillboardInstance3d>,
    pub splats: Vec<SplatInstance3d>,
    pub clusters: Vec<ClusterInstance3d>,
    pub terrains: Vec<(u32, u32, [f32; 3], bool)>,
    pub lights: LightsUniform3d,
    pub env: EnvUniform3d,
    pub neural_refine: Option<NeuralRefine3d>,
    pub sdf_scene: Option<SdfFrame3d>,
    pub depth_lines: Vec<DebugLineVert3d>,
    pub xray_lines: Vec<DebugLineVert3d>,
    pub skin_palettes: Vec<Vec<BoneMat3x4>>,
    pub morph_batches: Vec<Vec<(u16, f32)>>,
}

fn fx_f(v: Fx) -> f32 {
    v.0 as f32 / 65536.0
}
fn vec_f(v: Vec3Fx) -> [f32; 3] {
    [fx_f(v.x), fx_f(v.y), fx_f(v.z)]
}
fn quat_f(q: QuatFx) -> [f32; 4] {
    q.components_q30().map(|c| c as f32 / 1_073_741_824.0)
}
fn rel_lerp(pe: WorldPos3, pp: WorldPos3, ce: WorldPos3, cp: WorldPos3, t: f32) -> [f32; 3] {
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
fn quat_mat([x, y, z, w]: [f32; 4]) -> [[f32; 4]; 4] {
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
    pl: &DrawList3d,
    cl: &DrawList3d,
    p_it: Option<&DrawItem3d>,
    c_it: &DrawItem3d,
    t: f32,
) -> (Vec<BoneMat3x4>, Vec<(u16, f32)>) {
    let DrawItem3d::SkinnedMesh {
        mesh: cmesh,
        skin_pose: cs,
        morph_weights: cm,
        ..
    } = *c_it
    else {
        return (Vec::new(), Vec::new());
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
    let pal = match prev_match {
        Some((ps, _)) => pl
            .skin_slice(ps)
            .iter()
            .zip(c_mats)
            .map(|(&pa, &ca)| {
                let (pr, cr) = (affine_rows(pa), affine_rows(ca));
                [0, 1, 2].map(|r| [0, 1, 2, 3].map(|c| pr[r][c] + (cr[r][c] - pr[r][c]) * t))
            })
            .collect(),
        None => c_mats.iter().copied().map(affine_rows).collect(),
    };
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
fn interp_splat_skin(
    pl: &DrawList3d,
    cl: &DrawList3d,
    p_it: Option<&DrawItem3d>,
    cloud: SplatCloudId,
    cs: DrawSlice3d,
    t: f32,
) -> Option<Vec<BoneMat3x4>> {
    let c_mats = cl.skin_slice(cs);
    if c_mats.is_empty() {
        return None;
    }
    let prev_slice = p_it.and_then(|it| match *it {
        DrawItem3d::SplatCloud {
            cloud: pcloud,
            skin_pose: ps,
            ..
        } if pcloud == cloud && pl.skin_slice(ps).len() == c_mats.len() => Some(ps),
        _ => None,
    });
    let pal = match prev_slice {
        Some(ps) => pl
            .skin_slice(ps)
            .iter()
            .zip(c_mats)
            .map(|(&pa, &ca)| {
                let (pr, cr) = (affine_rows(pa), affine_rows(ca));
                [0, 1, 2].map(|r| [0, 1, 2, 3].map(|c| pr[r][c] + (cr[r][c] - pr[r][c]) * t))
            })
            .collect(),
        None => c_mats.iter().copied().map(affine_rows).collect(),
    };
    Some(pal)
}
fn interp_cluster_skin(
    pl: &DrawList3d,
    cl: &DrawList3d,
    p_it: Option<&DrawItem3d>,
    mesh: ClusterMeshId,
    cs: DrawSlice3d,
    t: f32,
) -> Option<Vec<BoneMat3x4>> {
    let c_mats = cl.skin_slice(cs);
    if c_mats.is_empty() {
        return None;
    }
    let prev_slice = p_it.and_then(|it| match *it {
        DrawItem3d::ClusterMesh {
            mesh: pmesh,
            skin_pose: ps,
            ..
        } if pmesh == mesh && pl.skin_slice(ps).len() == c_mats.len() => Some(ps),
        _ => None,
    });
    let pal = match prev_slice {
        Some(ps) => pl
            .skin_slice(ps)
            .iter()
            .zip(c_mats)
            .map(|(&pa, &ca)| {
                let (pr, cr) = (affine_rows(pa), affine_rows(ca));
                [0, 1, 2].map(|r| [0, 1, 2, 3].map(|c| pr[r][c] + (cr[r][c] - pr[r][c]) * t))
            })
            .collect(),
        None => c_mats.iter().copied().map(affine_rows).collect(),
    };
    Some(pal)
}
fn interp_dynamic_cluster_skin(
    pl: &DrawList3d,
    cl: &DrawList3d,
    p_it: Option<&DrawItem3d>,
    mesh_key: u64,
    cs: DrawSlice3d,
    t: f32,
) -> Option<Vec<BoneMat3x4>> {
    let c_mats = cl.skin_slice(cs);
    if c_mats.is_empty() {
        return None;
    }
    let prev_slice = p_it.and_then(|it| match *it {
        DrawItem3d::DynamicClusterMesh {
            mesh: pmesh,
            skin_pose: ps,
            ..
        } if pmesh.key == mesh_key && pl.skin_slice(ps).len() == c_mats.len() => Some(ps),
        _ => None,
    });
    let pal = match prev_slice {
        Some(ps) => pl
            .skin_slice(ps)
            .iter()
            .zip(c_mats)
            .map(|(&pa, &ca)| {
                let (pr, cr) = (affine_rows(pa), affine_rows(ca));
                [0, 1, 2].map(|r| [0, 1, 2, 3].map(|c| pr[r][c] + (cr[r][c] - pr[r][c]) * t))
            })
            .collect(),
        None => c_mats.iter().copied().map(affine_rows).collect(),
    };
    Some(pal)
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
    let prev_cam_q = quat_f(pc.orientation);
    let cam_q = slerp_f(prev_cam_q, quat_f(cc.orientation), t);
    let view = quat_mat([-cam_q[0], -cam_q[1], -cam_q[2], cam_q[3]]);
    let prev_view = quat_mat([
        -prev_cam_q[0],
        -prev_cam_q[1],
        -prev_cam_q[2],
        prev_cam_q[3],
    ]);
    let proj = proj_mat(cc.projection, asp);
    let prev_proj = proj_mat(pc.projection, asp);
    let camera_view_proj =
        [0, 1, 2, 3].map(|c| [0, 1, 2, 3].map(|r| (0..4).map(|k| proj[k][r] * view[c][k]).sum()));
    let prev_camera_view_proj = [0, 1, 2, 3]
        .map(|c| [0, 1, 2, 3].map(|r| (0..4).map(|k| prev_proj[k][r] * prev_view[c][k]).sum()));
    let cz = |p: [f32; 3]| view[0][2] * p[0] + view[1][2] * p[1] + view[2][2] * p[2];
    let mut pmap: HashMap<(u32, Discriminant<DrawItem3d>), &DrawItem3d> = HashMap::new();
    for (id, _, it) in pl.items() {
        pmap.entry((*id, discriminant(it))).or_insert(it);
    }
    let (
        mut opaque_draws,
        mut transparent_draws,
        mut billboards,
        mut splats,
        mut clusters,
        mut terrains,
        mut lights,
        mut skin_palettes,
        mut morph_batches,
    ) = (
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
    for (idx, (id, snap, item)) in cl.items().iter().enumerate() {
        let item_index = idx as u32;
        let p_it = (!snap)
            .then(|| pmap.get(&(*id, discriminant(item))).copied())
            .flatten();
        if let Some((mut kind, pose, sc, material, cast_shadows)) = geom(item) {
            if let DrawKind3d::SkinnedMesh {
                ref mut palette_index,
                ref mut morph_index,
                ..
            } = kind
            {
                let (pal, morphs) = interp_skin(pl, cl, p_it, item, t);
                *palette_index = skin_palettes.len() as u32;
                *morph_index = morph_batches.len() as u32;
                skin_palettes.push(pal);
                morph_batches.push(morphs);
            }
            let (pp, pr, ps) = p_it.and_then(geom).map_or(
                (pose.pos, quat_f(pose.rot), vec_f(sc)),
                |(_, p, s, _, _)| (p.pos, quat_f(p.rot), vec_f(s)),
            );
            let cam_rel_pos = rel_lerp(pe, pp, ce, pose.pos, t);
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
        } else if let DrawItem3d::SplatCloud {
            pose,
            scale: sc,
            cloud,
            skin_pose,
            tint,
            scale_mul,
            softness_mul,
            mode,
            cast_shadows,
        } = *item
        {
            let palette_index = interp_splat_skin(pl, cl, p_it, cloud, skin_pose, t).map(|pal| {
                let idx = skin_palettes.len() as u32;
                skin_palettes.push(pal);
                idx
            });
            let (pp, pr, ps) =
                p_it.map_or((pose.pos, quat_f(pose.rot), vec_f(sc)), |it| match *it {
                    DrawItem3d::SplatCloud {
                        pose: p, scale: s, ..
                    } => (p.pos, quat_f(p.rot), vec_f(s)),
                    _ => (pose.pos, quat_f(pose.rot), vec_f(sc)),
                });
            let cam_rel_pos = rel_lerp(pe, pp, ce, pose.pos, t);
            let (rot, cs) = (slerp_f(pr, quat_f(pose.rot), t), vec_f(sc));
            let scale = [0, 1, 2].map(|k| ps[k] + (cs[k] - ps[k]) * t);
            splats.push(SplatInstance3d {
                draw_id: *id,
                item_index,
                cloud,
                cam_rel_pos,
                rot,
                scale,
                palette_index,
                tint,
                scale_mul: fx_f(scale_mul).max(0.05),
                softness_mul: fx_f(softness_mul).max(0.1),
                mode,
                cast_shadows,
                cam_space_z: cz(cam_rel_pos),
            });
        } else if let DrawItem3d::ClusterMesh {
            pose,
            scale: sc,
            mesh,
            skin_pose,
            tint,
            pixel_error_target,
            mode,
            cast_shadows,
        } = *item
        {
            let palette_index = interp_cluster_skin(pl, cl, p_it, mesh, skin_pose, t).map(|pal| {
                let idx = skin_palettes.len() as u32;
                skin_palettes.push(pal);
                idx
            });
            let (pp, pr, ps) =
                p_it.map_or((pose.pos, quat_f(pose.rot), vec_f(sc)), |it| match *it {
                    DrawItem3d::ClusterMesh {
                        pose: p, scale: s, ..
                    } => (p.pos, quat_f(p.rot), vec_f(s)),
                    _ => (pose.pos, quat_f(pose.rot), vec_f(sc)),
                });
            let cam_rel_pos = rel_lerp(pe, pp, ce, pose.pos, t);
            let prev_raw = pe.delta_raw(pp);
            let prev_cam_rel_pos = [
                prev_raw[0] as f32 / 65536.0,
                prev_raw[1] as f32 / 65536.0,
                prev_raw[2] as f32 / 65536.0,
            ];
            let (rot, cs) = (slerp_f(pr, quat_f(pose.rot), t), vec_f(sc));
            let scale = [0, 1, 2].map(|k| ps[k] + (cs[k] - ps[k]) * t);
            clusters.push(ClusterInstance3d {
                draw_id: *id,
                item_index,
                mesh: ClusterMeshSource::Static(mesh),
                cam_rel_pos,
                rot,
                scale,
                prev_cam_rel_pos,
                prev_rot: pr,
                prev_scale: ps,
                palette_index,
                tint,
                pixel_error_target: fx_f(pixel_error_target).max(0.25),
                mode,
                cast_shadows,
                cam_space_z: cz(cam_rel_pos),
            });
        } else if let DrawItem3d::DynamicClusterMesh {
            pose,
            scale: sc,
            mesh,
            skin_pose,
            tint,
            pixel_error_target,
            mode,
            cast_shadows,
        } = *item
        {
            if let Some(blob) = cl.dynamic_cluster(mesh).cloned() {
                let palette_index =
                    interp_dynamic_cluster_skin(pl, cl, p_it, mesh.key, skin_pose, t).map(|pal| {
                        let idx = skin_palettes.len() as u32;
                        skin_palettes.push(pal);
                        idx
                    });
                let (pp, pr, ps) =
                    p_it.map_or((pose.pos, quat_f(pose.rot), vec_f(sc)), |it| match *it {
                        DrawItem3d::DynamicClusterMesh {
                            pose: p, scale: s, ..
                        } => (p.pos, quat_f(p.rot), vec_f(s)),
                        _ => (pose.pos, quat_f(pose.rot), vec_f(sc)),
                    });
                let cam_rel_pos = rel_lerp(pe, pp, ce, pose.pos, t);
                let prev_raw = pe.delta_raw(pp);
                let prev_cam_rel_pos = [
                    prev_raw[0] as f32 / 65536.0,
                    prev_raw[1] as f32 / 65536.0,
                    prev_raw[2] as f32 / 65536.0,
                ];
                let (rot, cs) = (slerp_f(pr, quat_f(pose.rot), t), vec_f(sc));
                let scale = [0, 1, 2].map(|k| ps[k] + (cs[k] - ps[k]) * t);
                clusters.push(ClusterInstance3d {
                    draw_id: *id,
                    item_index,
                    mesh: ClusterMeshSource::Dynamic(blob),
                    cam_rel_pos,
                    rot,
                    scale,
                    prev_cam_rel_pos,
                    prev_rot: pr,
                    prev_scale: ps,
                    palette_index,
                    tint,
                    pixel_error_target: fx_f(pixel_error_target).max(0.25),
                    mode,
                    cast_shadows,
                    cam_space_z: cz(cam_rel_pos),
                });
            }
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
            terrains.push((*id, item_index, rel_lerp(pe, orig, ce, orig, t), cs));
        } else if let Some(cp) = lpos(item) {
            let pp = p_it.and_then(lpos).unwrap_or(cp);
            lights.push((item_index, rel_lerp(pe, pp, ce, cp, t)));
        }
    }
    transparent_draws.sort_by(|a, b| a.cam_space_z.total_cmp(&b.cam_space_z));
    billboards.sort_by(|a, b| a.cam_space_z.total_cmp(&b.cam_space_z));
    splats.sort_by(|a, b| a.cam_space_z.total_cmp(&b.cam_space_z));
    let eye_raw = WorldPos3::default().delta_raw(ce);
    let p_eye_raw = WorldPos3::default().delta_raw(pe);
    let camera_eye_mod = [0, 1, 2].map(|k| {
        let v = (((1.0 - f64::from(t)) * p_eye_raw[k] as f64 + f64::from(t) * eye_raw[k] as f64)
            / 65536.0)
            .rem_euclid(256.0);
        v as f32
    });
    let eye_world = [0, 1, 2].map(|k| {
        (((1.0 - f64::from(t)) * p_eye_raw[k] as f64 + f64::from(t) * eye_raw[k] as f64) / 65536.0)
            as f32
    });
    let near_far = match cc.projection {
        Projection3d::Perspective { near, far, .. }
        | Projection3d::Orthographic { near, far, .. } => {
            let n = fx_f(near).max(1e-3);
            [n, fx_f(far).max(n + 1e-2)]
        }
    };
    let sdf_scene = cl
        .sdf_scene()
        .filter(|s| s.enabled)
        .cloned()
        .map(|scene| SdfFrame3d {
            eye_world,
            near_far,
            scene,
        });
    let mut depth_lines = Vec::new();
    let mut xray_lines = Vec::new();
    for dl in cl.debug_lines() {
        let ra = ce.delta_raw(dl.a);
        let rb = ce.delta_raw(dl.b);
        let pa = [
            ra[0] as f32 / 65536.0,
            ra[1] as f32 / 65536.0,
            ra[2] as f32 / 65536.0,
        ];
        let pb = [
            rb[0] as f32 / 65536.0,
            rb[1] as f32 / 65536.0,
            rb[2] as f32 / 65536.0,
        ];
        let c = [
            crate::palette::srgb_to_linear(dl.color.r),
            crate::palette::srgb_to_linear(dl.color.g),
            crate::palette::srgb_to_linear(dl.color.b),
            f32::from(dl.color.a) / 255.0,
        ];
        let dst = if dl.xray {
            &mut xray_lines
        } else {
            &mut depth_lines
        };
        dst.push(DebugLineVert3d { pos: pa, rgba: c });
        dst.push(DebugLineVert3d { pos: pb, rgba: c });
    }
    Frame3d {
        viewport_px: vp,
        camera_view_proj,
        prev_camera_view_proj,
        camera_rot: quat_mat(cam_q),
        camera_eye_mod,
        opaque_draws,
        transparent_draws,
        billboards,
        splats,
        clusters,
        terrains,
        lights: LightsUniform3d(lights),
        env: EnvUniform3d(cl.environment()),
        neural_refine: cl.neural_refine(),
        sdf_scene,
        depth_lines,
        xray_lines,
        skin_palettes,
        morph_batches,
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
