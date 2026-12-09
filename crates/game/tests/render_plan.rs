use fixed::{Fx, WorldPos};
use game::render::{
    CameraDesc, CameraId, Filter, HudResolution, LayerRange, MaterialId, PostPass, PostStage,
    Quality, RenderPlan, Resolution, Scale, TargetContent, TargetDesc, TargetId, TextureRef,
    Viewport,
};
use game::{Color, DrawItem, Rgba, View};

fn view(x: i32) -> View {
    View {
        center: WorldPos::from_units(Fx::from_int(x), Fx::ZERO),
        half_height: Fx::from_int(10),
    }
}

fn dot() -> DrawItem {
    DrawItem::Circle {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        radius: Fx::ONE,
        color: Color::Red,
    }
}

#[test]
fn camera_defaults_and_builders() {
    let plain = CameraDesc::new(view(1));
    assert_eq!(plain.viewport, Viewport::FULL);
    assert_eq!(plain.layers, LayerRange::ALL);
    assert_eq!((plain.ambient, plain.clear), (None, None));
    assert!(plain.post.is_empty() && !plain.pointer && !plain.listener);
    let built = CameraDesc::new(view(1))
        .viewport(Viewport::LEFT_HALF)
        .layers(-4..=4)
        .ambient(40)
        .clear(Rgba::rgb(1, 2, 3))
        .post(PostPass::Pixelate { cell: 4 })
        .post(PostPass::Chromatic { offset: Fx::ONE })
        .pointer()
        .listener();
    assert_eq!(built.viewport, Viewport::LEFT_HALF);
    assert_eq!(built.layers, LayerRange { min: -4, max: 4 });
    assert_eq!(
        (built.ambient, built.clear),
        (Some(40), Some(Rgba::rgb(1, 2, 3)))
    );
    assert_eq!(built.post.len(), 2);
    assert_eq!(built.post[0], PostPass::Pixelate { cell: 4 });
    assert!(built.pointer && built.listener);
}

#[test]
fn target_defaults_and_builders() {
    let plain = TargetDesc::new([192, 108], view(2));
    assert_eq!(plain.size, [192, 108]);
    assert_eq!(plain.content, TargetContent::Layers(LayerRange::ALL));
    assert_eq!(plain.ambient, None);
    assert_eq!(plain.clear, Rgba::new(0, 0, 0, 0));
    assert_eq!(plain.filter, Filter::Nearest);
    assert!(plain.post.is_empty());
    let layered = TargetDesc::new([8, 8], view(2)).layers(-8..=0);
    assert_eq!(
        layered.content,
        TargetContent::Layers(LayerRange { min: -8, max: 0 })
    );
    let listed = TargetDesc::new([8, 8], view(2))
        .list()
        .ambient(10)
        .clear(Rgba::rgb(9, 9, 9))
        .filter(Filter::Linear)
        .post(PostPass::Pixelate { cell: 2 });
    assert_eq!(listed.content, TargetContent::List);
    assert_eq!(listed.ambient, Some(10));
    assert_eq!(listed.clear, Rgba::rgb(9, 9, 9));
    assert_eq!(listed.filter, Filter::Linear);
    assert_eq!(listed.post, vec![PostPass::Pixelate { cell: 2 }]);
}

#[test]
fn a_new_plan_is_default() {
    let plan = RenderPlan::default();
    assert!(plan.is_default());
    assert!(plan.cameras().is_empty() && plan.targets().is_empty());
    assert!(plan.passes(PostStage::World).is_empty() && plan.passes(PostStage::Final).is_empty());
    assert_eq!(plan.params(MaterialId::new("flash")), None);
    assert_eq!(plan.resolution_mode(), Resolution::Native);
    assert_eq!(plan.quality_override(), None);
}

#[test]
fn every_kind_of_entry_makes_the_plan_non_default() {
    let edits: [fn(&mut RenderPlan); 6] = [
        |p| p.camera(CameraId(0), CameraDesc::new(view(0))),
        |p| {
            p.target(TargetId(0), TargetDesc::new([4, 4], view(0)));
        },
        |p| p.post(PostStage::Final, PostPass::Pixelate { cell: 3 }),
        |p| p.material_params(MaterialId::new("m"), [[Fx::ZERO; 4]; 4], [None, None]),
        |p| {
            p.resolution(Resolution::Fixed {
                size: [320, 180],
                scale: Scale::Integer,
                hud: HudResolution::Native,
            })
        },
        |p| p.quality(Quality::Reduced),
    ];
    for edit in edits {
        let mut plan = RenderPlan::default();
        edit(&mut plan);
        assert!(!plan.is_default(), "{plan:?}");
        plan.clear();
        assert!(plan.is_default(), "{plan:?}");
    }
}

#[test]
fn repeated_ids_replace_in_place() {
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(2), CameraDesc::new(view(1)));
    plan.camera(CameraId(0), CameraDesc::new(view(2)));
    plan.camera(CameraId(2), CameraDesc::new(view(3)));
    let ids: Vec<_> = plan.cameras().iter().map(|c| (c.0, c.1.view)).collect();
    assert_eq!(ids, vec![(CameraId(2), view(3)), (CameraId(0), view(2))]);

    plan.target(TargetId(5), TargetDesc::new([4, 4], view(1)).list())
        .push(1, false, dot());
    plan.target(TargetId(1), TargetDesc::new([2, 2], view(1)));
    plan.target(TargetId(5), TargetDesc::new([6, 6], view(1)).list())
        .push(2, false, dot());
    let t: Vec<_> = plan
        .targets()
        .iter()
        .map(|t| (t.0, t.1.size, t.2.items().len()))
        .collect();
    assert_eq!(t, vec![(TargetId(5), [6, 6], 1), (TargetId(1), [2, 2], 0)]);
    assert_eq!(plan.targets()[0].2.items()[0].0, 2);

    let m = MaterialId::new("flash");
    let tex = [Some(TextureRef::Target(TargetId(1))), None];
    plan.material_params(m, [[Fx::ONE; 4]; 4], [None, None]);
    plan.material_params(m, [[Fx(3); 4]; 4], tex);
    assert_eq!(plan.params(m), Some(&([[Fx(3); 4]; 4], tex)));
}

#[test]
fn passes_keep_insertion_order_per_stage() {
    let mut plan = RenderPlan::default();
    plan.post(PostStage::World, PostPass::Pixelate { cell: 1 });
    plan.post(PostStage::Final, PostPass::Pixelate { cell: 2 });
    plan.post(PostStage::World, PostPass::Pixelate { cell: 3 });
    let cells = |s| -> Vec<u8> {
        plan.passes(s)
            .iter()
            .map(|p| match p {
                PostPass::Pixelate { cell } => *cell,
                _ => 0,
            })
            .collect()
    };
    assert_eq!(cells(PostStage::World), vec![1, 3]);
    assert_eq!(cells(PostStage::Final), vec![2]);
    plan.quality(Quality::Full);
    assert_eq!(plan.quality_override(), Some(Quality::Full));
}
