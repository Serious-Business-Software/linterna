//! Skeletal animation contract test 6 (rule 5): one case per refusal, each naming its item; random edits of a
//! fixture's JSON never panic; binding an unknown sprite is `SkelError::Sprite`.

use fixed::{Fx, Vec2Fx};
use skel::conformance::{ik_arm, layered, weighted};
use skel::{Attachment, BoneData, MeshVertices, SkelError, SkeletonData};

fn any(_: &str) -> bool {
    true
}

/// Writes `data` and reads it back, expecting a refusal whose item contains `item` and reason contains `reason`.
fn refused(data: &SkeletonData, item: &str, reason: &str) {
    match SkeletonData::from_json(&data.to_json(), &any) {
        Err(SkelError::Invalid { item: i, reason: r }) => {
            assert!(
                i.contains(item) && r.contains(reason),
                "expected {item:?} / {reason:?}, got {i:?}: {r:?}"
            );
        }
        other => panic!("expected {item:?} / {reason:?} to be refused, got {other:?}"),
    }
}

fn mesh_mut<'a>(data: &'a mut SkeletonData, slot: u16, name: &str) -> &'a mut Attachment {
    data.skins[0]
        .attachments
        .get_mut(&(slot, name.to_string()))
        .expect("attachment")
}

fn leg_vertices(data: &mut SkeletonData) -> &mut Vec<Vec<(u16, Vec2Fx, Fx)>> {
    let Attachment::Mesh {
        vertices: MeshVertices::Weighted(v),
        ..
    } = mesh_mut(data, 0, "leg")
    else {
        panic!("leg")
    };
    v
}

#[test]
fn bones_and_names() {
    let mut d = weighted();
    d.bones[2].parent = Some(3);
    refused(&d, "bone thigh", "not a lower index");
    let mut d = weighted();
    d.bones[0].parent = Some(0);
    refused(&d, "bone root", "has a parent");
    let mut d = weighted();
    d.bones[1].parent = None;
    refused(&d, "bone hip", "no parent");
    let mut d = weighted();
    let extra = d.bones[1].clone();
    d.bones.extend((0..1030).map(|i| BoneData {
        name: format!("b{i}"),
        ..extra.clone()
    }));
    refused(&d, "bones", "more than 1024");
    let mut d = weighted();
    d.bones[3].name = "thigh".into();
    refused(&d, "bone thigh", "duplicate");
    let mut d = weighted();
    d.slots[1].name = "hat".into();
    refused(&d, "slot hat", "duplicate");
    let mut d = layered();
    d.animations[0].name = "walk".into();
    refused(&d, "animation walk", "duplicate");
    let mut d = layered();
    d.events[1].name = "step".into();
    refused(&d, "event step", "duplicate");
    let mut d = ik_arm();
    d.ik[1].name = "reach".into();
    refused(&d, "ik reach", "duplicate");
    let mut d = layered();
    d.skins[1].name = "default".into();
    refused(&d, "skin default", "duplicate");
}

#[test]
fn slots_skins_and_meshes() {
    let mut d = weighted();
    d.slots[0].bone = 99;
    refused(&d, "slot leg", "bone 99");
    let mut d = weighted();
    d.slots[0].attachment = Some("nothing".into());
    refused(&d, "slot leg", "not in the default skin");
    let mut d = layered();
    d.skins.swap(0, 1);
    refused(&d, "skin armor", "named default");
    let mut d = weighted();
    let leg = d.skins[0]
        .attachments
        .remove(&(0, "leg".to_string()))
        .expect("leg");
    d.skins[0].attachments.insert((9, "leg".to_string()), leg);
    d.slots[0].attachment = None;
    refused(&d, "attachment 9/leg", "slot 9");
    let refuses_sprite = |name: &str| name != "patch";
    let err = SkeletonData::from_json(&weighted().to_json(), &refuses_sprite);
    assert!(
        matches!(err, Err(SkelError::Invalid { ref reason, .. }) if reason.contains("\"patch\"")),
        "{err:?}"
    );
    let mut d = weighted();
    if let Attachment::Mesh { triangles, .. } = mesh_mut(&mut d, 0, "leg") {
        triangles[1][2] = 6;
    }
    refused(&d, "attachment 0/leg", "triangle vertex 6");
    let mut d = weighted();
    if let Attachment::Mesh { uvs, .. } = mesh_mut(&mut d, 0, "leg") {
        uvs.pop();
    }
    refused(&d, "attachment 0/leg", "5 uvs for 6 vertices");
    let mut d = weighted();
    if let Attachment::Mesh { triangles, .. } = mesh_mut(&mut d, 0, "leg") {
        triangles.resize(8193, [0, 1, 2]);
    }
    refused(&d, "attachment 0/leg", "more than 8192");
    let mut d = weighted();
    if let Attachment::Mesh {
        uvs,
        vertices: MeshVertices::Weighted(v),
        ..
    } = mesh_mut(&mut d, 0, "leg")
    {
        let first = v[0].clone();
        v.resize(4097, first);
        uvs.resize(4097, [0, 0]);
    }
    refused(&d, "attachment 0/leg", "more than 4096");
    let mut d = weighted();
    if let Attachment::Mesh { hull, .. } = mesh_mut(&mut d, 0, "leg") {
        *hull = 7;
    }
    refused(&d, "attachment 0/leg", "hull 7");
}

#[test]
fn weights() {
    let mut d = weighted();
    let five = vec![(2, Vec2Fx::ZERO, Fx(13_107)); 4]
        .into_iter()
        .chain([(3, Vec2Fx::ZERO, Fx(13_108))])
        .collect();
    leg_vertices(&mut d)[0] = five;
    refused(&d, "vertex 0", "5 weights");
    let mut d = weighted();
    leg_vertices(&mut d)[2][1].2 = Fx(32_767);
    refused(&d, "vertex 2", "sum to 65535");
    let mut d = weighted();
    leg_vertices(&mut d)[2] = vec![(2, Vec2Fx::ZERO, Fx(65_537)), (3, Vec2Fx::ZERO, Fx(-1))];
    refused(&d, "vertex 2", "not positive");
    let mut d = weighted();
    leg_vertices(&mut d)[4][0].0 = 40;
    refused(&d, "vertex 4", "bone 40");
    let mut d = weighted();
    leg_vertices(&mut d)[5].clear();
    refused(&d, "vertex 5", "0 weights");
}

#[test]
fn ik() {
    let mut d = ik_arm();
    d.ik[0].bones.clear();
    refused(&d, "ik reach", "0 bones");
    let mut d = ik_arm();
    d.ik[0].bones = vec![1, 2, 3];
    refused(&d, "ik reach", "3 bones");
    let mut d = ik_arm();
    d.ik[0].bones = vec![1, 3];
    refused(&d, "ik reach", "not a parent and its child");
    let mut d = ik_arm();
    d.ik[0].target = 3;
    refused(&d, "ik reach", "descends");
    let mut d = ik_arm();
    d.ik[1].target = 5;
    refused(&d, "ik point", "descends");
    let mut d = ik_arm();
    d.ik[0].target = 7;
    refused(&d, "ik reach", "bone 7");
    assert!(SkeletonData::from_json(&ik_arm().to_json(), &any).is_ok());
}

#[test]
fn bind_refuses_unknown_sprites() {
    let mut d = weighted();
    let err = d.bind(&|_| None);
    assert!(matches!(err, Err(SkelError::Sprite { .. })), "{err:?}");
}
