use ai::{BehaviorTree, ParallelPolicy, Status};

#[derive(Default)]
struct Ctx {
    log: Vec<&'static str>,
    second_ticks: u32,
    third_ticks: u32,
}

#[test]
fn sequence_stops_at_failure_and_resumes_a_running_child() {
    let tree = BehaviorTree::<Ctx>::builder()
        .sequence()
        .action(|ctx| {
            ctx.log.push("first");
            Status::Success
        })
        .action(|ctx| {
            ctx.log.push("second");
            ctx.second_ticks += 1;
            if ctx.second_ticks < 2 {
                Status::Running
            } else {
                Status::Success
            }
        })
        .action(|ctx| {
            ctx.log.push("third");
            Status::Success
        })
        .end()
        .build();
    let mut runtime = tree.runtime();
    let mut ctx = Ctx::default();

    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Running);
    assert_eq!(ctx.log, ["first", "second"]);
    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Success);
    assert_eq!(ctx.log, ["first", "second", "second", "third"]);

    let tree = BehaviorTree::<Ctx>::builder()
        .sequence()
        .action(|ctx| {
            ctx.log.push("one");
            Status::Success
        })
        .action(|ctx| {
            ctx.log.push("fail");
            Status::Failure
        })
        .action(|ctx| {
            ctx.log.push("never");
            Status::Success
        })
        .end()
        .build();
    let mut runtime = tree.runtime();
    ctx.log.clear();
    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Failure);
    assert_eq!(ctx.log, ["one", "fail"]);
}

#[test]
fn selector_tries_children_in_order_and_resumes() {
    let tree = BehaviorTree::<Ctx>::builder()
        .selector()
        .action(|ctx| {
            ctx.log.push("fail");
            Status::Failure
        })
        .action(|ctx| {
            ctx.log.push("slow");
            ctx.second_ticks += 1;
            if ctx.second_ticks < 2 {
                Status::Running
            } else {
                Status::Success
            }
        })
        .action(|ctx| {
            ctx.log.push("never");
            Status::Success
        })
        .end()
        .build();
    let mut runtime = tree.runtime();
    let mut ctx = Ctx::default();

    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Running);
    assert_eq!(ctx.log, ["fail", "slow"]);
    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Success);
    assert_eq!(ctx.log, ["fail", "slow", "slow"]);
}

#[test]
fn parallel_policies_agree_on_success_and_failure() {
    let succeed_one = BehaviorTree::<Ctx>::builder()
        .parallel(ParallelPolicy::SucceedOnOne)
        .action(|ctx| {
            ctx.log.push("success");
            Status::Success
        })
        .action(|ctx| {
            ctx.log.push("running");
            Status::Running
        })
        .end()
        .build();
    let mut runtime = succeed_one.runtime();
    let mut ctx = Ctx::default();
    assert_eq!(succeed_one.tick(&mut runtime, &mut ctx), Status::Success);
    assert_eq!(ctx.log, ["success", "running"]);

    let succeed_all = BehaviorTree::<Ctx>::builder()
        .parallel(ParallelPolicy::SucceedOnAll)
        .action(|ctx| {
            ctx.log.push("first");
            Status::Success
        })
        .action(|ctx| {
            ctx.log.push("second");
            ctx.third_ticks += 1;
            if ctx.third_ticks < 2 {
                Status::Running
            } else {
                Status::Success
            }
        })
        .end()
        .build();
    let mut runtime = succeed_all.runtime();
    ctx.log.clear();
    assert_eq!(succeed_all.tick(&mut runtime, &mut ctx), Status::Running);
    assert_eq!(ctx.log, ["first", "second"]);
    assert_eq!(succeed_all.tick(&mut runtime, &mut ctx), Status::Success);
    assert_eq!(ctx.log, ["first", "second", "second"]);

    let fail_all = BehaviorTree::<Ctx>::builder()
        .parallel(ParallelPolicy::SucceedOnAll)
        .action(|_| Status::Success)
        .action(|_| Status::Failure)
        .end()
        .build();
    let mut runtime = fail_all.runtime();
    assert_eq!(fail_all.tick(&mut runtime, &mut ctx), Status::Failure);
}

#[test]
fn empty_composites_have_neutral_results() {
    let sequence = BehaviorTree::<Ctx>::builder().sequence().end().build();
    let selector = BehaviorTree::<Ctx>::builder().selector().end().build();
    let mut ctx = Ctx::default();

    let mut sequence_runtime = sequence.runtime();
    assert_eq!(
        sequence.tick(&mut sequence_runtime, &mut ctx),
        Status::Success
    );
    let mut selector_runtime = selector.runtime();
    assert_eq!(
        selector.tick(&mut selector_runtime, &mut ctx),
        Status::Failure
    );
}
