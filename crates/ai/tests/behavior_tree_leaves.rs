use ai::{BehaviorTree, Leaf, Status};

struct Ctx {
    count: u32,
    allowed: bool,
}

struct CountLeaf;

impl Leaf<Ctx> for CountLeaf {
    fn tick(&self, ctx: &mut Ctx) -> Status {
        ctx.count += 1;
        if ctx.count >= 2 {
            Status::Success
        } else {
            Status::Running
        }
    }
}

#[test]
fn condition_leaf_maps_truth_to_success_and_failure() {
    let tree = BehaviorTree::<Ctx>::builder()
        .condition(|ctx| ctx.allowed)
        .build();
    let mut runtime = tree.runtime();
    let mut ctx = Ctx {
        count: 0,
        allowed: false,
    };

    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Failure);
    ctx.allowed = true;
    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Success);
}

#[test]
fn action_and_custom_leaves_tick_through_the_tree() {
    let tree = BehaviorTree::<Ctx>::builder()
        .action(|ctx| {
            ctx.count += 10;
            Status::Success
        })
        .build();
    let mut runtime = tree.runtime();
    let mut ctx = Ctx {
        count: 0,
        allowed: true,
    };

    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Success);
    assert_eq!(ctx.count, 10);

    let custom = BehaviorTree::<Ctx>::builder().leaf(CountLeaf).build();
    let mut runtime = custom.runtime();
    let mut ctx = Ctx {
        count: 0,
        allowed: true,
    };
    assert_eq!(runtime.len(), 1);
    assert_eq!(custom.tick(&mut runtime, &mut ctx), Status::Running);
    assert_eq!(custom.tick(&mut runtime, &mut ctx), Status::Success);
    assert_eq!(ctx.count, 2);
}
