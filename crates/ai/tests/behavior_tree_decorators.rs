use ai::{BehaviorTree, Status};

#[derive(Default)]
struct Ctx {
    calls: u32,
    log: Vec<&'static str>,
}

#[test]
fn inverter_and_succeeder_transform_terminal_statuses() {
    let inverter = BehaviorTree::<Ctx>::builder()
        .inverter()
        .action(|ctx| {
            ctx.calls += 1;
            Status::Failure
        })
        .end()
        .build();
    let mut runtime = inverter.runtime();
    let mut ctx = Ctx::default();
    assert_eq!(inverter.tick(&mut runtime, &mut ctx), Status::Success);
    assert_eq!(ctx.calls, 1);

    let succeeder = BehaviorTree::<Ctx>::builder()
        .succeeder()
        .action(|ctx| {
            ctx.calls += 1;
            Status::Failure
        })
        .end()
        .build();
    let mut runtime = succeeder.runtime();
    assert_eq!(succeeder.tick(&mut runtime, &mut ctx), Status::Success);
    assert_eq!(ctx.calls, 2);
}

#[test]
fn decorators_pass_running_through_and_resume_the_child() {
    let tree = BehaviorTree::<Ctx>::builder()
        .inverter()
        .action(|ctx| {
            ctx.calls += 1;
            if ctx.calls < 2 {
                Status::Running
            } else {
                Status::Success
            }
        })
        .end()
        .build();
    let mut runtime = tree.runtime();
    let mut ctx = Ctx::default();
    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Running);
    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Failure);
    assert_eq!(ctx.calls, 2);
}

#[test]
fn repeat_runs_the_child_n_times_and_stops_on_failure() {
    let tree = BehaviorTree::<Ctx>::builder()
        .repeat(3)
        .action(|ctx| {
            ctx.calls += 1;
            Status::Success
        })
        .end()
        .build();
    let mut runtime = tree.runtime();
    let mut ctx = Ctx::default();
    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Success);
    assert_eq!(ctx.calls, 3);

    let failing = BehaviorTree::<Ctx>::builder()
        .repeat(5)
        .action(|ctx| {
            ctx.calls += 1;
            Status::Failure
        })
        .end()
        .build();
    let mut runtime = failing.runtime();
    assert_eq!(failing.tick(&mut runtime, &mut ctx), Status::Failure);
    assert_eq!(ctx.calls, 4);

    let zero = BehaviorTree::<Ctx>::builder()
        .repeat(0)
        .action(|ctx| {
            ctx.calls += 1;
            Status::Success
        })
        .end()
        .build();
    let mut runtime = zero.runtime();
    assert_eq!(zero.tick(&mut runtime, &mut ctx), Status::Success);
    assert_eq!(ctx.calls, 4);
}

#[test]
fn repeat_until_failure_succeeds_when_the_child_fails() {
    let tree = BehaviorTree::<Ctx>::builder()
        .repeat_until_failure()
        .action(|ctx| {
            ctx.calls += 1;
            if ctx.calls < 3 {
                Status::Success
            } else {
                Status::Failure
            }
        })
        .end()
        .build();
    let mut runtime = tree.runtime();
    let mut ctx = Ctx::default();
    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Success);
    assert_eq!(ctx.calls, 3);
}

#[test]
fn cooldown_counts_ticks_after_the_child_finishes() {
    let tree = BehaviorTree::<Ctx>::builder()
        .cooldown(2)
        .action(|ctx| {
            ctx.calls += 1;
            ctx.log.push("run");
            Status::Success
        })
        .end()
        .build();
    let mut runtime = tree.runtime();
    let mut ctx = Ctx::default();

    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Success);
    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Failure);
    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Failure);
    assert_eq!(ctx.calls, 1);
    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Success);
    assert_eq!(ctx.calls, 2);
}

#[test]
fn timeout_fails_a_child_that_runs_too_long_in_ticks() {
    let tree = BehaviorTree::<Ctx>::builder()
        .timeout(3)
        .action(|ctx| {
            ctx.calls += 1;
            Status::Running
        })
        .end()
        .build();
    let mut runtime = tree.runtime();
    let mut ctx = Ctx::default();

    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Running);
    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Running);
    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Failure);
    assert_eq!(ctx.calls, 3);
    assert_eq!(tree.tick(&mut runtime, &mut ctx), Status::Running);
    assert_eq!(ctx.calls, 4);

    let quick = BehaviorTree::<Ctx>::builder()
        .timeout(3)
        .action(|ctx| {
            ctx.calls += 1;
            if ctx.calls < 6 {
                Status::Running
            } else {
                Status::Success
            }
        })
        .end()
        .build();
    let mut runtime = quick.runtime();
    assert_eq!(quick.tick(&mut runtime, &mut ctx), Status::Running);
    assert_eq!(quick.tick(&mut runtime, &mut ctx), Status::Success);
}
