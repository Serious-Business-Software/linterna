//! SK-3a1 (rule 2): each data type's JSON form, with defaults and unknown fields refused.

use fixed::{Fx, Vec2Fx};
use skel::{
    Attachment, BoneData, Curve, Inherit, Key, Local, MeshVertices, Skin, SpriteRef, Timeline,
};

#[test]
fn bones_take_defaults() {
    let bone: BoneData = serde_json::from_str(r#"{"name":"a","length":65536}"#).expect("bone");
    assert_eq!(bone.parent, None);
    assert_eq!(bone.setup, Local::IDENTITY);
    assert_eq!(bone.inherit, Inherit::Normal);
    let local: Local = serde_json::from_str(r#"{"rotation":-5}"#).expect("local");
    assert_eq!(
        local,
        Local {
            rotation: Fx(-5),
            ..Local::IDENTITY
        }
    );
    let text = serde_json::to_string(&bone).expect("writes");
    assert!(
        text.starts_with(r#"{"name":"a","length":65536,"setup":{"x":0,"#),
        "{text}"
    );
    let child: BoneData =
        serde_json::from_str(r#"{"name":"b","parent":0,"length":0,"inherit":"no_rotation"}"#)
            .expect("child");
    assert_eq!(
        (child.parent, child.inherit),
        (Some(0), Inherit::NoRotation)
    );
}

#[test]
fn unknown_fields_and_fractions_are_refused() {
    for bad in [
        r#"{"name":"a","length":0,"colour":1}"#,
        r#"{"name":"a","length":1.5}"#,
        r#"{"name":"a","length":0,"setup":{"spin":1}}"#,
        r#"{"name":"a","length":0,"inherit":"no_scale_or_reflection"}"#,
    ] {
        assert!(serde_json::from_str::<BoneData>(bad).is_err(), "{bad}");
    }
}

#[test]
fn skins_are_lists_of_attachments() {
    let text = r#"{"name":"default","attachments":[
        {"slot":1,"name":"muzzle","attachment":{"point":{"x":65536,"y":0,"rotation":0}}},
        {"slot":0,"name":"cape","attachment":{"mesh":{"sprite":"cape","frame":2,"uvs":[[0,0]],"triangles":[],
            "vertices":{"weighted":[[[0,1,2,65536]]]},"hull":1,"color":{"r":1,"g":2,"b":3,"a":4}}}},
        {"slot":0,"name":"box","attachment":{"bounding_box":{"vertices":{"plain":[[3,-4]]}}}}]}"#;
    let skin: Skin = serde_json::from_str(text).expect("skin");
    let keys: Vec<_> = skin.attachments.keys().cloned().collect();
    assert_eq!(
        keys,
        [
            (0, "box".to_string()),
            (0, "cape".to_string()),
            (1, "muzzle".to_string())
        ]
    );
    let Attachment::Mesh {
        sprite, vertices, ..
    } = &skin.attachments[&(0, "cape".to_string())]
    else {
        panic!("mesh")
    };
    assert_eq!(sprite, &SpriteRef::unbound("cape"));
    assert_eq!(
        vertices,
        &MeshVertices::Weighted(vec![vec![(0, Vec2Fx::new(Fx(1), Fx(2)), Fx::ONE)]])
    );
    let again: Skin =
        serde_json::from_str(&serde_json::to_string(&skin).expect("writes")).expect("reads");
    assert_eq!(again, skin);
    let dup = text.replace("\"name\":\"box\"", "\"name\":\"cape\"");
    let err = serde_json::from_str::<Skin>(&dup).expect_err("duplicate");
    assert!(
        err.to_string()
            .contains("duplicate attachment \"cape\" on slot 0"),
        "{err}"
    );
}

#[test]
fn timelines_are_tagged_and_curves_default_to_linear() {
    let text = r#"{"bone":{"bone":2,"channel":"shear_y","keys":[{"time_us":0,"value":-7},
        {"time_us":5,"value":3,"curve":"stepped"},{"time_us":9,"value":1,"curve":{"bezier":{"control":[[6,0],[8,9]]}}}]}}"#;
    let timeline: Timeline = serde_json::from_str(text).expect("timeline");
    let Timeline::Bone { keys, .. } = &timeline else {
        panic!("bone")
    };
    assert_eq!(
        keys[0],
        Key {
            time_us: 0,
            value: -7,
            curve: Curve::Linear
        }
    );
    assert_eq!(keys[1].curve, Curve::Stepped);
    let Curve::Bezier(b) = &keys[2].curve else {
        panic!("bezier")
    };
    assert_eq!(b.control, [(6, 0), (8, 9)]);
    let written = serde_json::to_string(&timeline).expect("writes");
    assert!(written.contains(r#"{"time_us":0,"value":-7}"#), "{written}");
    assert!(serde_json::from_str::<Timeline>(r#"{"path":{}}"#).is_err());
}
