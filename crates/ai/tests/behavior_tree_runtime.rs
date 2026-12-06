use ai::{BehaviorTree, Status, TreeRuntime};
use fixed::StateHash;
use game::StateHasher;

#[derive(Default)]
struct Ctx {
    first: u32,
    second: u32,
    third: u32,
}

fn tree() -> BehaviorTree<Ctx> {
    BehaviorTree::<Ctx>::builder()
        .sequence()
        .action(|ctx| {
            ctx.first += 1;
            Status::Success
        })
        .cooldown(2)
        .action(|ctx| {
            ctx.second += 1;
            Status::Success
        })
        .end()
        .action(|ctx| {
            ctx.third += 1;
            if ctx.third < 2 {
                Status::Running
            } else {
                Status::Success
            }
        })
        .end()
        .build()
}

#[test]
fn runtime_round_trips_and_hashes_identically() {
    let tree = tree();
    let mut runtime = TreeRuntime::with_tree(&tree);
    let mut ctx = Ctx::default();

    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Running);
    let json = serde_json::to_string(&runtime).unwrap();
    let mut restored: TreeRuntime = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, runtime);

    let mut before = StateHasher::new();
    runtime.hash(&mut before);
    let before = before.finish();
    let mut after = StateHasher::new();
    restored.hash(&mut after);
    assert_eq!(before, after.finish());

    let mut restored_ctx = Ctx {
        third: 1,
        ..Ctx::default()
    };
    assert_eq!(tree.tick(&mut restored, &mut restored_ctx), Status::Success);
    assert_eq!(restored_ctx.first, 0);
    assert_eq!(restored_ctx.second, 0);
    assert_eq!(restored_ctx.third, 2);
}

fn run_swarm() -> StateHash {
    let tree = tree();
    let mut runtimes: Vec<TreeRuntime> =
        (0..1_000).map(|_| TreeRuntime::with_tree(&tree)).collect();
    let mut contexts: Vec<Ctx> = (0..1_000).map(|_| Ctx::default()).collect();

    for _ in 0..20 {
        for (runtime, ctx) in runtimes.iter_mut().zip(contexts.iter_mut()) {
            tree.tick(runtime, ctx);
        }
    }

    let mut hash = StateHasher::new();
    for runtime in &runtimes {
        runtime.hash(&mut hash);
    }
    hash.finish()
}

#[test]
fn one_thousand_agents_share_one_tree_and_hash_the_same_on_two_runs() {
    let first = run_swarm();
    let second = run_swarm();
    assert_eq!(first, second);
}
