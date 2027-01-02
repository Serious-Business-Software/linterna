//! Instantiating `.scene3d.json` documents and nested `PrefabRef` assets into a [`Scene3d`].

use crate::blob::scaled_blob;
use crate::format::{NodeMeta, NodePayload, Scene3dDoc, SceneNodeDoc};
use crate::{Node3dId, Scene3d, Scene3dError, Transform3d};
use content::ContentSet;
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use std::collections::BTreeMap;

fn ferr(msg: impl std::fmt::Display) -> Scene3dError {
    Scene3dError::Format(msg.to_string())
}

fn angle_from_fx_deg(deg: Fx) -> Angle {
    let wrapped = i128::from(deg.raw()).rem_euclid(360i128 << 16);
    Angle((((wrapped << 16) + 180) / 360) as u32)
}

fn parse_rot(n: &SceneNodeDoc) -> Result<QuatFx, Scene3dError> {
    match (n.rot_deg, n.quat_q30) {
        (Some(_), Some(_)) => Err(ferr("node sets both rot_deg and quat_q30")),
        (Some([rx, ry, rz]), None) => Ok(QuatFx::from_yaw_pitch_roll(
            angle_from_fx_deg(ry.0),
            angle_from_fx_deg(rx.0),
            angle_from_fx_deg(rz.0),
        )),
        (None, Some(q)) => {
            QuatFx::from_q30_exact(q).ok_or_else(|| ferr(format!("invalid quat_q30 {q:?}")))
        }
        (None, None) => Ok(QuatFx::IDENTITY),
    }
}

fn instantiate_doc(
    scene: &mut Scene3d,
    doc: &Scene3dDoc,
    prefix: Option<&str>,
    attach_to: Option<Node3dId>,
    content: &ContentSet,
    stack: &mut Vec<String>,
) -> Result<(), Scene3dError> {
    let qualify = |name: &str| prefix.map_or_else(|| name.to_string(), |p| format!("{p}.{name}"));
    let mut ids = BTreeMap::new();
    for (name, nd) in &doc.nodes {
        let tr = Transform3d {
            pos: Vec3Fx::new(nd.pos[0].0, nd.pos[1].0, nd.pos[2].0),
            rot: parse_rot(nd)?,
            scale: Vec3Fx::new(nd.scale[0].0, nd.scale[1].0, nd.scale[2].0),
        };
        let id = scene.spawn(qualify(name), tr)?;
        let meta = NodeMeta {
            payload: nd.payload.clone(),
            material: nd.material.clone(),
            collider: nd.collider,
        };
        scene.set_meta(id, meta)?;
        ids.insert(name.as_str(), id);
    }
    for (name, nd) in &doc.nodes {
        let child_id = ids[name.as_str()];
        let parent_id = match nd.parent.as_deref() {
            Some(p) => Some(
                *ids.get(p)
                    .ok_or_else(|| ferr(format!("node {name:?} has unknown parent {p:?}")))?,
            ),
            None => attach_to,
        };
        scene.reparent(child_id, parent_id)?;
        if let Some(NodePayload::PrefabRef { path, overrides }) = &nd.payload {
            if stack.iter().any(|s| s == path) {
                return Err(ferr(format!("prefab cycle at {path:?}")));
            }
            let text = content
                .text(path)
                .map_err(ferr)?
                .ok_or_else(|| ferr(format!("missing prefab {path:?}")))?;
            let mut sub = Scene3dDoc::from_json_str(text)?;
            sub.apply_overrides(overrides)?;
            stack.push(path.clone());
            let res = instantiate_doc(
                scene,
                &sub,
                Some(&qualify(name)),
                Some(child_id),
                content,
                stack,
            );
            stack.pop();
            res?;
        }
    }
    Ok(())
}

impl Scene3d {
    pub fn from_doc(doc: &Scene3dDoc, content: &ContentSet) -> Result<Scene3d, Scene3dError> {
        let origin = doc.origin.map_or(WorldPos3::ORIGIN, |[x, y, z]| {
            WorldPos3::from_units(x.0, y.0, z.0)
        });
        let mut scene = Scene3d::new(origin);
        instantiate_doc(&mut scene, doc, None, None, content, &mut Vec::new())?;
        for id in scene.ids() {
            if let Some(NodePayload::Blob { blend, parts, .. }) =
                scene.meta(id).and_then(|meta| meta.payload.as_ref())
            {
                let name = &scene.node(id).ok_or(Scene3dError::UnknownNode(id))?.name;
                let scale = scene.blob_scale(id).ok_or_else(|| {
                    ferr(format!("blob node {name:?} and its parents need positive uniform scales that fit fixed-point"))
                })?;
                let (_, rotation, _) = scene.world_pose(id).ok_or(Scene3dError::UnknownNode(id))?;
                scaled_blob(*blend, parts, scale, rotation)
                    .map_err(|message| ferr(format!("blob node {name:?}: {message}")))?;
            }
        }
        Ok(scene)
    }
}
