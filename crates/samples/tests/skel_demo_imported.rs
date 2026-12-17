//! `skel_demo` runs on a skeleton imported by `cargo xtask assets` (skeletal animation contract, rule 29): the
//! demo's skeleton is the generated `SKEL_DEMO`, read from a Spine export, with its images bound to the samples'
//! atlas under `skel_demo/`, its generated id constants resolve, and `register()` makes it findable by name.

use linterna::skel::{Attachment, lookup};
use samples::skel_demo::hero;
use samples::skeletons::{self, SKEL_DEMO, skel_demo};

#[test]
fn the_demo_uses_the_imported_skeleton() {
    assert_eq!(hero(), *SKEL_DEMO);
    let data = SKEL_DEMO.data();
    assert_eq!(data.name, "skel_demo");
    assert_eq!(data.source.as_deref(), Some("spine 4.2.40"));
    let mut images = Vec::new();
    for skin in &data.skins {
        for attachment in skin.attachments.values() {
            if let Attachment::Region { sprite, .. } = attachment {
                images.push(sprite.id.expect("bound to the atlas").name());
            }
        }
    }
    images.sort_unstable();
    images.dedup();
    assert_eq!(
        images,
        [
            "skel_demo/arm",
            "skel_demo/armor",
            "skel_demo/body",
            "skel_demo/head",
            "skel_demo/head_hurt",
            "skel_demo/leg",
            "skel_demo/shadow"
        ]
    );
    assert_eq!(
        *skel_demo::anim::WALK,
        data.animation("walk").expect("walk")
    );
    assert_eq!(*skel_demo::bone::REACH, data.bone("reach").expect("reach"));
    assert_eq!(*skel_demo::skin::ARMOR, data.skin("armor").expect("armor"));
    assert_eq!(
        *skel_demo::ik::REACH,
        data.ik_constraint("reach").expect("reach")
    );
    assert_eq!(*skel_demo::event::STEP, data.event("step").expect("step"));
    skeletons::register();
    assert_eq!(
        lookup("skel_demo", data.fingerprint).expect("registered"),
        *SKEL_DEMO
    );
}
